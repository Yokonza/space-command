//! What the brain may do to Space Command itself when the person says it (`sc_brain::own`). Each order goes the same way
//! as its button in the window.

use super::*;
use sc_brain::own::{Ai, Order, Own, Sends};

pub(super) struct Me(pub(super) std::sync::Weak<App>);

impl Me {
    fn app(&self) -> Result<Arc<App>, String> {
        self.0.upgrade().ok_or_else(|| "The app is closing.".into())
    }
}

#[async_trait::async_trait]
impl Own for Me {
    async fn ais(&self) -> Vec<Ai> {
        let Ok(a) = self.app() else { return vec![] };
        let mut all: Vec<Ai> = a.ai_found().await.iter().filter_map(found).collect();
        // Those with a key or an address of their own are known by the connections page.
        let conns = lock(&a.saved).state.connections.clone();
        for (id, c) in &conns {
            if c.status != "ready" || all.iter().any(|a| a.id == *id) {
                continue;
            }
            all.extend(net::connector(id).filter(|c| !c.roles.is_empty()).map(|c| Ai {
                id: c.id.clone(),
                name: connections::shown(&c.id).into(),
                installed: true,
                roles: c.roles.clone(),
                ..Ai::default()
            }));
        }
        all
    }

    async fn routines(&self) -> Vec<String> {
        match self.app() {
            Ok(a) => a.hands.routines().await.unwrap_or_default(),
            Err(_) => vec![],
        }
    }

    fn runs(&self) -> bool {
        self.app().is_ok_and(|a| a.beside_runs())
    }

    fn sends(&self) -> Option<Sends> {
        let a = self.app().ok()?;
        let (state, fields) = {
            let s = lock(&a.saved);
            (s.state.clone(), s.fields.clone())
        };
        let on = |p: &str| state.settings.pointer(p).cloned().unwrap_or(Value::Null);
        // Everything that answers from elsewhere is refused then.
        if on("/privacy/device_only") == true {
            return Some(Sends::default());
        }
        let role = |r: &str| state.roles.get(r).cloned().flatten();
        let name = |id: &str| match id.split(':').next().unwrap_or(id) {
            "custom-address" => "the server at your own address".to_string(),
            id => connections::shown(id).trim_start_matches("Live voice: ").to_string(),
        };
        // Not proven to be on this PC counts as away: the home network, and Ollama's cloud models, which its server here
        // passes on. What stands behind an address of the person's own nobody can tell.
        let away = |v: &String| {
            v.starts_with("custom-address")
                || v.starts_with("ollama") && v.contains("cloud")
                || net::on_this_pc(v, &fields).is_err()
        };
        // A voice is here when it is Windows', a download of ours or a file of the person's.
        let voice = |v: &String| {
            let id = v.split(':').next().unwrap_or(v);
            let here =
                id == "windows-voices" || net::catalog().downloads.iter().any(|d| d.id == *v) || Path::new(v).is_absolute();
            !here
        };
        let all = |who: Vec<Option<String>>| {
            let mut names: Vec<String> = who.into_iter().flatten().map(|v| name(&v)).collect();
            names.dedup();
            (!names.is_empty()).then(|| names.join(" and "))
        };
        let live = on("/voice/live").as_str().filter(|l| !l.is_empty()).map(String::from);
        let brain = role("brain").filter(away);
        let looks = |v: &String| on("/privacy/send_screen") != "never" && net::sees(v);
        Some(Sends {
            pictures: all(vec![
                brain.clone().filter(looks),
                role("vision").filter(away).filter(|_| on("/privacy/send_screen") != "never"),
                live.clone().filter(|_| on("/privacy/send_screen") != "never"),
            ]),
            ai: all(vec![brain]),
            hears: all(vec![role("hear").filter(voice), live.clone()]),
            speaks: all(vec![role("speak").filter(voice), live]),
            updates: crate::update::daily(&state.settings),
        })
    }

    async fn act(&self, order: &Order) -> Result<String, String> {
        let a = self.app()?;
        match order {
            Order::Set(path, v) => {
                let old = a.settings().pointer(&format!("/{}", path.replace('.', "/"))).cloned().unwrap_or(Value::Null);
                a.set(path, v.clone()).await?;
                // Emptied when the order began: several changes are undone together.
                lock(&a.undo_setting).get_or_insert_default().push((*path, old));
                Ok(settings::changed_line(&[(*path, v.clone())]))
            }
            Order::Page(p) => {
                a.ui.show_main(p);
                Ok("It is open.".into())
            }
            Order::Character(on) => {
                a.hide_character(!on);
                Ok(if *on { "I am back." } else { "Hidden. Unhide in the tray menu brings me back." }.into())
            }
            Order::UseAi { id, model, role } if aisetup::sets_up(id) => {
                let r = a.ai_setup(id, model.as_deref(), role).await;
                let say = r["say"].as_str().unwrap_or_default().to_string();
                if r["ok"] == true { Ok(say) } else { Err(say) }
            }
            Order::UseAi { id, model, role } => {
                let name = connections::shown(id);
                let value = match model {
                    Some(m) if m.starts_with(&format!("{id}:")) => m.clone(),
                    Some(m) => format!("{id}:{m}"),
                    None => a.usual(id).await.ok_or(format!("{name} has no model to use. Choose one in Connections."))?,
                };
                a.choose(role, &value)?;
                Ok(format!("{name} {} for you now.", if *role == "vision" { "looks at the screen" } else { "thinks" }))
            }
            Order::RemoveAi(id) => {
                a.disconnect(id).await;
                // A model file the app runs itself is kept under this name.
                if id == "llama-cpp" {
                    a.disconnect(net::THIS_PC).await;
                }
                Ok(format!("{} is removed from Space Command. The program itself stays on this PC.", connections::shown(id)))
            }
            Order::DeleteRoutine(name) => {
                a.delete_routine(name).await?;
                Ok(format!("The routine {name} is deleted."))
            }
        }
    }
}

/// One of `ai_found`'s, as the brain reads it.
fn found(v: &Value) -> Option<Ai> {
    let text = |v: &Value, k: &str| v[k].as_str().map(String::from);
    let id = text(v, "id")?;
    let models = v["models"].as_array().into_iter().flatten();
    Some(Ai {
        name: text(v, "name")?,
        local: v["kind"] == "local",
        installed: v["installed"] == true,
        models: models.filter_map(|m| Some((text(m, "id")?, text(m, "name")?))).collect(),
        roles: net::connector(&id)?.roles.clone(),
        id,
    })
}

impl App {
    /// The model of a connected AI when the person names none: the one it has a job with, or the first it lists.
    async fn usual(&self, id: &str) -> Option<String> {
        let has = |v: &String| v.split(':').next() == Some(id);
        if let Some(v) = lock(&self.saved).state.roles.values().flatten().find(|v| has(v)) {
            return Some(v.clone());
        }
        net::models(id, &self.fields(id)).await.ok()?.first()?["id"].as_str().map(String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{Mute, Rec};

    /// Each order the person can say does what its button does.
    #[tokio::test]
    async fn own_orders_do_what_the_buttons_do() {
        let dir = std::env::temp_dir().join(format!("sc-app-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let seen = Arc::new(Mutex::new(vec![]));
        let a = App::at(dir.clone(), Box::new(Rec(seen.clone())), Box::new(Mute));
        let me = Me(a.me.clone());
        me.act(&Order::Set("look.theme", json!("dark"))).await.unwrap();
        if !crate::store::wake_word() {
            let no = me.act(&Order::Set("voice.wake_word", json!(true))).await;
            assert_eq!(no, Err("The wake word is not in this version.".into()), "said, not done");
        }
        assert_eq!(a.get("/look/theme"), "dark");
        assert!(lock(&a.undo_setting).is_some(), "Undo knows the theme before");
        me.act(&Order::Page("memory")).await.unwrap();
        assert!(lock(&seen).contains(&"show_main memory".to_string()));
        me.act(&Order::Character(false)).await.unwrap();
        assert!(a.state().hidden);
        me.act(&Order::Character(true)).await.unwrap();
        assert!(!a.state().hidden);
        a.edit(|s| {
            let c = Conn { status: "ready".into(), message: String::new(), tested: None, account: None };
            s.state.connections.insert("deepseek".into(), c);
        });
        let use_it = Order::UseAi { id: "deepseek".into(), model: Some("deepseek-chat".into()), role: "brain" };
        me.act(&use_it).await.unwrap();
        assert_eq!(a.state().roles["brain"].as_deref(), Some("deepseek:deepseek-chat"));
        me.act(&Order::RemoveAi("deepseek".into())).await.unwrap();
        assert_eq!(a.state().roles["brain"], None);
        let no = me.act(&Order::UseAi { id: "nothing".into(), model: Some("x".into()), role: "brain" }).await;
        assert!(no.is_err(), "{no:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// "Is my data sent anywhere?": each choice on this PC and online. What is not proven to be here is named.
    #[test]
    fn where_the_words_go_follows_each_choice() {
        let dir = std::env::temp_dir().join(format!("sc-app-sends-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = App::at(dir.clone(), Box::new(Rec(Arc::default())), Box::new(Mute));
        let me = Me(a.me.clone());
        let to = |t: &str| (!t.is_empty()).then(|| t.to_string());
        let says = |roles: &[(&str, &str)], set: &[(&'static str, Value)], server: &str| {
            a.edit(|s| {
                s.state.roles.values_mut().for_each(|r| *r = None);
                for (r, v) in roles {
                    s.state.roles.insert(r.to_string(), Some(v.to_string()));
                }
                s.state.settings = crate::store::defaults();
                for (p, v) in set {
                    crate::store::set_setting(&mut s.state.settings, p, v.clone()).unwrap();
                }
                s.fields.clear();
                if !server.is_empty() {
                    s.fields.insert("ollama".into(), BTreeMap::from([("server".into(), server.into())]));
                }
            });
            me.sends().unwrap()
        };
        let none = Sends::default();
        assert_eq!(says(&[], &[], ""), none, "nothing is chosen");
        // The AI.
        for here in ["ollama:qwen3.5:4b", "this-pc:qwen3.5-4b"] {
            assert_eq!(says(&[("brain", here)], &[], ""), none, "{here}");
        }
        for (brain, name) in [("claude-code", "Claude Code"), ("deepseek:deepseek-chat", "DeepSeek"), ("odd:x", "odd")] {
            assert_eq!(says(&[("brain", brain)], &[], "").ai, to(name), "{brain}");
        }
        let lan = says(&[("brain", "ollama:qwen3.5:4b")], &[], "http://192.168.1.20:11434");
        assert_eq!(lan.ai, to("Ollama"), "another PC at home is not this PC");
        assert_eq!(says(&[("brain", "ollama:gpt-oss:120b-cloud")], &[], "").ai, to("Ollama"), "its server here passes it on");
        assert_eq!(says(&[("brain", "custom-address:x")], &[], "").ai, to("the server at your own address"));
        // Pictures.
        assert_eq!(says(&[("brain", "claude-code")], &[], "").pictures, to("Claude Code"));
        let never = [("privacy.send_screen", json!("never"))];
        assert_eq!(says(&[("brain", "claude-code"), ("vision", "gemini:x")], &never, "").pictures, None);
        let local = ("brain", "ollama:qwen3.5:4b");
        assert_eq!(says(&[local, ("vision", "gemini:x")], &[], ""), Sends { pictures: to("Google Gemini"), ..none.clone() });
        assert_eq!(says(&[local, ("vision", "ollama:gemma4:e4b")], &[], ""), none);
        // Hearing and the voice.
        let (ear, tongue) = (("hear", "moonshine-tiny-int8"), ("speak", "piper-lessac-medium"));
        assert_eq!(says(&[local, ear, tongue], &[], ""), none);
        assert_eq!(says(&[local, ("speak", "windows-voices:Microsoft Zira")], &[], ""), none);
        assert_eq!(says(&[local, ("hear", "deepgram"), tongue], &[], ""), Sends { hears: to("Deepgram"), ..none.clone() });
        assert_eq!(says(&[local, ear, ("speak", "elevenlabs:x")], &[], ""), Sends { speaks: to("ElevenLabs"), ..none.clone() });
        // Live voice hears, speaks and may look.
        let live = says(&[local], &[("voice.live", json!("gemini-live"))], "");
        assert_eq!((&live.hears, &live.speaks, &live.pictures, &live.ai), (&to("Gemini"), &to("Gemini"), &to("Gemini"), &None));
        // "Only this PC" refuses every one of them.
        let only = [("privacy.device_only", json!(true)), ("voice.live", json!("gemini-live"))];
        assert_eq!(says(&[("brain", "claude-code"), ("hear", "deepgram")], &only, ""), none);
        // The daily look for a new version: only in a build that looks, and not while it is switched off.
        crate::update::BEGUN.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(says(&[], &[("voice.live", json!("")), ("privacy.device_only", json!(false))], "").updates);
        assert!(!says(&[], &[("general.auto_update", json!(false))], "").updates);
        let only = [("general.auto_update", json!(true)), ("privacy.device_only", json!(true))];
        assert!(!says(&[], &only, "").updates);
        crate::update::BEGUN.store(false, std::sync::atomic::Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_was_found_is_read_with_its_jobs() {
        let v = json!({"id": "ollama", "name": "Ollama", "kind": "local", "installed": true, "models": [{"id": "ollama:a", "name": "a"}]});
        let ai = found(&v).unwrap();
        assert!(ai.local && ai.installed && ai.roles.contains(&"brain".to_string()));
        assert_eq!(ai.models, [("ollama:a".to_string(), "a".to_string())]);
    }
}
