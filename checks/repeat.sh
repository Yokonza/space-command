# Repeats one test program; when it hangs, shows where.
E=$(ls -t target/x86_64-pc-windows-gnullvm/debug/deps/$1-*.exe | head -1); N=0
[ -n "$(find hands core -name "*.rs" -newer $E)" ] && { echo "STALE BUILD"; exit 1; }
for i in $(seq 1 $2); do ./$E $3 >o.txt 2>&1 & J=$!; s=0; while kill -0 $J 2>/dev/null && [ $s -lt ${4:-20} ]; do sleep 1; s=$((s+1)); done
 if kill -0 $J 2>/dev/null; then W=$(cat /proc/$J/winpid); echo "HANG in run $i"; tail -3 o.txt; lldb -p $W --batch -o "thread backtrace all -c 14" -o detach 2>&1 | grep -E "thread #|frame" | cut -c1-110 | head -60; taskkill //F //PID $W >/dev/null; break; fi
 wait $J && N=$((N+1)) || { echo "FAIL"; grep -E "panicked|Err\(" o.txt; }; done; echo "$N good"; rm -f o.txt
