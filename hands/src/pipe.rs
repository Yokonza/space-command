//! The private connection to App (part 8; A4, B5). One client: our parent, as this user, on
//! this PC. It must say `Hello` with the secret first. Lines longer than `MAX_LINE` close it.

use sc_core::protocol::MAX_LINE;
use std::io::{self, BufRead, BufReader, Read};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::*;
use windows::core::{HSTRING, PWSTR};

pub const PREFIX: &str = r"\\.\pipe\space-command-";

/// The lock is for sending: one line at a time.
pub struct Pipe(HANDLE, Mutex<()>);
// The handle is only used through overlapped calls, which Windows allows from any thread.
unsafe impl Send for Pipe {}
unsafe impl Sync for Pipe {}
impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Reading and writing at the same time on one handle needs overlapped calls, or one blocks the other.
fn io(h: HANDLE, buf: &mut [u8], read: bool) -> io::Result<usize> {
    unsafe {
        let event = CreateEventW(None, true, false, None)?;
        let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
        let started =
            if read { ReadFile(h, Some(buf), None, Some(&mut ov)) } else { WriteFile(h, Some(buf), None, Some(&mut ov)) };
        let mut n = 0;
        let r = match started {
            Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => Err(e),
            _ => GetOverlappedResult(h, &ov, &mut n, true),
        };
        let _ = CloseHandle(event);
        r.map(|_| n as usize).map_err(|e| io::Error::other(e.message()))
    }
}

impl Read for &Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match io(self.0, buf, true) {
            // The other side closed: that is the end of the stream.
            Err(_) => Ok(0),
            r => r,
        }
    }
}

impl Pipe {
    /// Creates the pipe so only this user can open it, and only from this PC.
    pub fn create(name: &str) -> Result<Self, String> {
        let rest = name.strip_prefix(PREFIX).ok_or("the pipe name must start with the Space Command prefix")?;
        if rest.len() < 16 || !rest.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("the pipe name needs at least 16 random letters or digits".into());
        }
        unsafe {
            let sddl = HSTRING::from(format!("D:P(A;;GA;;;{})", user_sid()?));
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut sd, None)
                .map_err(|e| e.message())?;
            let sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: false.into(),
            };
            let h = CreateNamedPipeW(
                &HSTRING::from(name),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                1 << 16,
                1 << 16,
                0,
                Some(&sa),
            );
            let _ = LocalFree(Some(HLOCAL(sd.0)));
            if h.is_invalid() {
                return Err("could not create the pipe, or it already exists".into());
            }
            Ok(Self(h, Mutex::new(())))
        }
    }

    /// Waits for App. Returns the process id of whoever connected.
    pub fn accept(&self, limit: Duration) -> Result<u32, String> {
        unsafe {
            let event = CreateEventW(None, true, false, None).map_err(|e| e.message())?;
            let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
            let connected = match ConnectNamedPipe(self.0, Some(&mut ov)) {
                Ok(()) => true,
                // No data: it came and went before we looked. Who it was is still known.
                Err(e) if [ERROR_PIPE_CONNECTED, ERROR_NO_DATA].iter().any(|c| e.code() == c.to_hresult()) => true,
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    WaitForSingleObject(event, limit.as_millis() as u32) == WAIT_OBJECT_0 && {
                        let mut n = 0;
                        GetOverlappedResult(self.0, &ov, &mut n, false).is_ok()
                    }
                }
                Err(_) => false,
            };
            if !connected {
                let _ = CancelIoEx(self.0, Some(&ov));
            }
            let _ = CloseHandle(event);
            if !connected {
                return Err("App did not connect in time".into());
            }
            let mut pid = 0;
            GetNamedPipeClientProcessId(self.0, &mut pid).map_err(|e| e.message())?;
            Ok(pid)
        }
    }

    /// Ends the connection of whoever `accept` found, so the next one can come.
    pub fn put_out(&self) -> Result<(), String> {
        unsafe { DisconnectNamedPipe(self.0) }.map_err(|e| e.message())
    }

    pub fn reader(&self) -> Lines<'_> {
        Lines(BufReader::with_capacity(1 << 16, self))
    }

    /// One line. Locked, so replies and events never mix; a side that reads nothing holds up only its own pipe.
    pub fn send(&self, line: &str) -> io::Result<()> {
        let _one = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        let mut done = 0;
        while done < bytes.len() {
            match io(self.0, &mut bytes[done..], false)? {
                0 => return Err(io::Error::other("the pipe closed")),
                n => done += n,
            }
        }
        Ok(())
    }
}

pub struct Lines<'a>(BufReader<&'a Pipe>);

#[derive(Debug, PartialEq)]
pub enum Line {
    Text(String),
    TooLong,
    Closed,
}

impl Lines<'_> {
    pub fn next_line(&mut self) -> Line {
        let mut buf = vec![];
        match (&mut self.0).take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => Line::Closed,
            Ok(_) if buf.last() != Some(&b'\n') => {
                if buf.len() > MAX_LINE {
                    Line::TooLong
                } else {
                    Line::Closed
                }
            }
            Ok(_) => match String::from_utf8(buf) {
                Ok(s) => Line::Text(s.trim_end_matches(['\r', '\n']).to_string()),
                Err(_) => Line::TooLong,
            },
        }
    }
}

/// Same time whatever the secret, so it cannot be guessed one letter at a time.
pub fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn user_sid() -> Result<String, String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(|e| e.message())?;
        let mut buf = vec![0u8; 256];
        let mut n = 0;
        let r = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), buf.len() as u32, &mut n);
        let _ = CloseHandle(token);
        r.map_err(|e| e.message())?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).map_err(|e| e.message())?;
        let sid = s.to_string().map_err(|e| e.to_string());
        let _ = LocalFree(Some(HLOCAL(s.0.cast())));
        sid
    }
}

/// The process that started us, held open so its number cannot be reused while we run.
pub struct Parent {
    pub pid: u32,
    pub handle: HANDLE,
}
unsafe impl Send for Parent {}
unsafe impl Sync for Parent {}

impl Parent {
    pub fn find() -> Result<Self, String> {
        unsafe {
            let me = GetCurrentProcessId();
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| e.message())?;
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut pid = None;
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                if e.th32ProcessID == me {
                    pid = Some(e.th32ParentProcessID);
                    break;
                }
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
            let pid = pid.ok_or("could not find the program that started me")?;
            let handle = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                .map_err(|_| "the program that started me is gone")?;
            // A process started after us cannot be our parent: its number was reused.
            let born = |h| {
                let (mut c, mut x, mut k, mut u) = Default::default();
                GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u)
                    .map(|_| (c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64)
            };
            match (born(handle), born(GetCurrentProcess())) {
                (Ok(p), Ok(m)) if p <= m => Ok(Self { pid, handle }),
                _ => {
                    let _ = CloseHandle(handle);
                    Err("the program that started me is gone".into())
                }
            }
        }
    }

    /// Blocks until the parent ends.
    pub fn wait(&self) {
        unsafe { WaitForSingleObject(self.handle, INFINITE) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_compare_fully() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "abcd"));
        assert!(!same_secret("", "a"));
    }

    #[test]
    fn names_must_be_ours_and_random() {
        assert!(Pipe::create(r"\\.\pipe\other-0123456789abcdef").is_err());
        assert!(Pipe::create(&format!("{PREFIX}short")).is_err());
        assert!(Pipe::create(&format!("{PREFIX}0123456789abcdef/x")).is_err());
    }

    fn named(tail: &str) -> (String, Pipe, std::fs::File) {
        let name = format!("{PREFIX}{:08x}{tail}", std::process::id());
        let pipe = Pipe::create(&name).unwrap();
        let other = std::fs::OpenOptions::new().read(true).write(true).open(&name).unwrap();
        pipe.accept(Duration::from_secs(5)).unwrap();
        (name, pipe, other)
    }

    /// A pipe nobody uses any more is closed: the other side sees the end, and its name is free again.
    #[test]
    fn a_dropped_pipe_is_closed() {
        let (name, pipe, other) = named("dropped0");
        drop(pipe);
        // Looked at only when closed: a read on a pipe still open would wait for ever.
        assert!(Pipe::create(&name).is_ok(), "the old one is still open");
        assert_eq!((&other).read(&mut [0; 8]).unwrap_or(0), 0);
    }

    /// One side that reads nothing holds up only its own pipe.
    #[test]
    fn a_full_pipe_holds_up_no_other() {
        let ((_, full, deaf), (_, free, hears)) = (named("fullfull"), named("freefree"));
        let (say, said) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| full.send(&"x".repeat(1 << 20)));
            std::thread::sleep(Duration::from_millis(300));
            s.spawn(|| say.send(free.send("hello").is_ok()));
            let got = said.recv_timeout(Duration::from_secs(2));
            // Ends the stuck write, so the test ends too when it fails.
            drop(deaf);
            assert_eq!(got, Ok(true), "the other pipe waited");
        });
        let mut line = String::new();
        BufReader::new(hears).read_line(&mut line).unwrap();
        assert_eq!(line, "hello\n");
    }
}
