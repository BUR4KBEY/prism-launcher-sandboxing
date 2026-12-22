//! Headless commands share the editor's staging, refresh and confirmation paths.

use std::process::ExitCode;

use serde_json::{Value, json};

use crate::policy::{self, GRANTS, Policy};
use crate::prism::{Blocked, Guard, Installed, Instance, Outcome};
use crate::{App, Dialog, Edit, Origin, PRESETS, blocked_text, integrity};

const USAGE: &str = "--json list | show FOLDER | diagnose [FOLDER] | verify [FOLDER] | profile list | profile show NAME | plan [ACTION] | --apply ACTION";
const ACTIONS: &str = "setup | enable FOLDER | disable FOLDER | set FOLDER KEY=VALUE... | profile create NAME [KEY=VALUE...] | profile update NAME KEY=VALUE... | profile delete NAME | profile apply NAME FOLDER | check FOLDER on|off";

type Reply = Result<Value, String>;

pub fn run(mut app: App, args: Vec<String>) -> ExitCode {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let mut reply = execute(&mut app, &args).unwrap_or_else(|error| json!({"error": error}));
    let ok = reply["error"].is_null();
    reply["ok"] = json!(ok);
    println!("{reply}");
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn execute(app: &mut App, args: &[&str]) -> Reply {
    match args {
        ["--help"] | ["--json", "--help"] => Ok(json!({
            "usage": USAGE, "actions": ACTIONS, "version": env!("CARGO_PKG_VERSION"),
            "fields": {"keep_saves": "boolean", "online": "boolean", "audio": "boolean",
                       "allow": "JSON array of grant IDs", "mounts": "JSON array of {path:string,writable:boolean}"},
            "grants": GRANTS.iter().map(|(id, label, risk)| json!({"id": id, "label": label, "risk": risk})).collect::<Vec<_>>()
        })),
        ["--json", "list"] => Ok(json!({
            "instances": app.prism.instances.iter().map(|i| describe(app, i)).collect::<Vec<_>>(),
            "error": app.locked.as_ref().or(app.prism.error.as_ref())
        })),
        ["--json", "show", folder] => Ok(json!({
            "instance": describe(app, find(app, folder)?), "error": app.locked.as_ref().or(app.prism.error.as_ref())
        })),
        ["--json", command @ ("diagnose" | "verify"), rest @ ..] if rest.len() <= 1 => {
            let instance = rest.first().map(|folder| find(app, folder)).transpose()?;
            let status = instance.map(|i| integrity::inspect(&app.home, Some(&i.folder)));
            let status = status.as_ref().unwrap_or(&app.integrity);
            if *command == "verify" {
                let error = (!status.verified).then(|| status.warning.as_ref().unwrap_or(&status.app));
                return Ok(json!({"integrity": status, "error": error}));
            }
            let instances = match instance {
                Some(i) => std::slice::from_ref(i),
                None => &app.prism.instances,
            };
            Ok(json!({
                "version": env!("CARGO_PKG_VERSION"), "integrity": status,
                "settings": app.config_path.display().to_string(), "settings_error": app.locked, "profile_error": app.profile_error,
                "prism_error": app.prism.error, "configured": app.prism.configured,
                "blocked": app.blocked.as_ref().map(blocked_text), "wrapper": app.prism.wrapper.display().to_string(),
                "installed": match app.prism.installed {
                    Installed::Missing => "missing", Installed::Outdated => "outdated",
                    Installed::Copied => "copied", Installed::Current => "current",
                },
                "instances": instances.iter().map(|i| describe(app, i)).collect::<Vec<_>>(),
                "error": app.locked.as_ref().or(app.prism.error.as_ref()).or(app.profile_error.as_ref())
            }))
        }
        ["--json", "profile", "list"] => Ok(json!({
            "presets": PRESETS, "profiles": app.profiles, "error": app.profile_error
        })),
        ["--json", "profile", "show", name] => Ok(json!({"name": name, "policy": profile(app, name)?})),
        ["--json", "plan"] => change(app, &["setup"], false),
        ["--json", "plan", action @ ..] => change(app, action, false),
        ["--json", "--apply", action @ ..] => change(app, action, true),
        _ => Err(format!("Use plan to preview or --apply to write. Usage: {USAGE}")),
    }
}

fn find<'a>(app: &'a App, folder: &str) -> Result<&'a Instance, String> {
    app.instance(folder).ok_or_else(|| format!("Unknown instance folder: {folder}"))
}

fn describe(app: &App, i: &Instance) -> Value {
    let (guard, reason) = match &i.guard {
        Guard::Global => ("global", None),
        Guard::Own => ("own", None),
        Guard::Exposed(reason) => ("exposed", Some(reason)),
        Guard::Unreadable(reason) => ("unreadable", Some(reason)),
    };
    json!({
        "folder": i.folder, "name": i.name, "meta": i.meta, "guard": guard, "reason": reason,
        "hooks": i.hooks, "own_command": i.own, "flags": i.flags,
        "settings": app.locked.is_none().then(|| app.settings(&i.folder)),
        "granted": app.editable(i).then(|| app.granted(i))
    })
}

fn profile(app: &App, name: &str) -> Result<Policy, String> {
    if let Some((_, preset)) = PRESETS.iter().find(|(key, _)| *key == name) {
        return Ok(Policy::from(*preset));
    }
    if let Some(error) = &app.profile_error {
        return Err(error.clone());
    }
    app.profiles.get(name).cloned().ok_or_else(|| format!("Unknown profile: {name}"))
}

fn patch(mut policy: Policy, fields: &[&str]) -> Result<Policy, String> {
    let mut seen = std::collections::BTreeSet::new();
    for field in fields {
        let (key, value) = field.split_once('=').ok_or_else(|| format!("Expected KEY=VALUE: {field}"))?;
        if !seen.insert(key) {
            return Err(format!("Duplicate policy field: {key}"));
        }
        let boolean = || value.parse::<bool>().map_err(|_| format!("{key} must be true or false"));
        match key {
            "keep_saves" => policy.base.keep_saves = boolean()?,
            "online" => policy.base.online = boolean()?,
            "audio" => policy.base.audio = boolean()?,
            "allow" => {
                let ids: Vec<String> = serde_json::from_str(value).map_err(|e| format!("Invalid allow: {e}"))?;
                policy.allow.clear();
                for id in ids {
                    if !policy.allow.insert(id) {
                        return Err("Duplicate allow entry".into());
                    }
                }
            }
            "mounts" => policy.mounts = serde_json::from_str(value).map_err(|e| format!("Invalid mounts: {e}"))?,
            _ => return Err(format!("Unknown policy field: {key}")),
        }
    }
    Ok(policy)
}

fn change(app: &mut App, action: &[&str], apply: bool) -> Reply {
    if let Some(error) = &app.locked {
        return Err(error.clone());
    }
    if action.iter().any(|arg| matches!(*arg, "--json" | "--apply")) {
        return Err(format!("Options must appear once, before the action. Usage: {USAGE}"));
    }
    let mut result = match action {
        ["setup"] => review(app, Origin::All, apply),
        ["enable", folder] => review(app, Origin::Protect(vec![folder.to_string()]), apply),
        ["disable", folder] => review(app, Origin::Disable(vec![folder.to_string()]), apply),
        ["set", folder, fields @ ..] if !fields.is_empty() => {
            let policy = patch(app.granted(find(app, folder)?), fields)?;
            access(app, folder, policy, apply)
        }
        ["profile", "apply", name, folder] => access(app, folder, profile(app, name)?, apply),
        ["profile", op @ ("create" | "update" | "delete"), name, fields @ ..] => {
            if let Some(error) = &app.profile_error {
                return Err(error.clone());
            }
            if !policy::valid_name(name) {
                return Err("Use a non-reserved profile name of 1–48 characters without surrounding spaces.".into());
            }
            let old = app.profiles.get(*name);
            let new = match (*op, old) {
                ("create", Some(_)) => return Err(format!("Profile already exists: {name}")),
                ("create", None) => Some(patch(Policy::default(), fields)?),
                (_, None) => return Err(format!("Unknown profile: {name}")),
                ("update", Some(value)) if !fields.is_empty() => Some(patch(value.clone(), fields)?),
                ("delete", Some(_)) if fields.is_empty() => None,
                _ => return Err(format!("Expected: {ACTIONS}")),
            };
            if let Some(policy) = &new {
                policy.validate(&app.home)?;
            }
            let result = json!({"name": name, "before": old, "after": new});
            if apply {
                app.save_profile(name, new)?;
            }
            Ok(result)
        }
        ["check", folder, state @ ("on" | "off")] => {
            find(app, folder)?;
            let enabled = *state == "on";
            let status = integrity::inspect(&app.home, Some(folder));
            let blocked = app.blocked.as_ref().map(blocked_text);
            let unavailable = (!status.available).then(|| status.refusal());
            let error = blocked.as_deref().or(unavailable);
            if apply && error.is_none() {
                integrity::set_plugin(&app.home, folder, enabled, false)?;
            }
            Ok(json!({"folder": folder, "before": status.installed, "after": enabled,
                      "available": status.available, "blocked": blocked, "warning": status.warning, "error": error}))
        }
        _ => Err(format!("Expected: {ACTIONS}")),
    }?;
    result["applied"] = json!(apply && result["error"].is_null());
    Ok(result)
}

fn access(app: &mut App, folder: &str, policy: Policy, apply: bool) -> Reply {
    let i = find(app, folder)?;
    if !app.editable(i) {
        return Err(format!("Cannot edit {folder}: enable the sandbox first or repair its command."));
    }
    if policy.base.or(i.flags) != policy.base {
        return Err("A launch flag forces this permission. Migrate flags with setup first.".into());
    }
    policy.validate(&app.home)?;
    let mut result = json!({"folder": folder, "before": app.settings(folder), "granted": policy, "flags": i.flags});
    app.stage(folder, Edit::Profile(policy));
    if let Some(after) = app.draft.get(folder) {
        result["after"] = json!(after);
        if apply {
            app.save_access(false);
            if let Some(error) = &app.save_error {
                return Err(error.clone());
            }
            if !app.undo_access.contains_key(folder) {
                return Err(app.notice.clone().unwrap_or_else(|| "Access changed. Review again.".into()));
            }
        }
    } else {
        result["after"] = result["before"].clone();
    }
    Ok(result)
}

fn review(app: &mut App, origin: Origin, apply: bool) -> Reply {
    let enabling = matches!(origin, Origin::Protect(_));
    let folder = match &origin {
        Origin::Protect(folders) | Origin::Disable(folders) => folders.first().cloned(),
        _ => None,
    };
    app.review(origin);
    if let Some(error) = app.locked.as_ref().or(app.prism.error.as_ref()) {
        return Err(error.clone());
    }
    if let Some(Blocked::Path(error)) = &app.blocked {
        return Err(error.clone());
    }
    if let Some(folder) = &folder {
        let i = find(app, folder)?;
        if let Guard::Unreadable(reason) = &i.guard {
            return Err(reason.clone());
        }
        // A correct command can still point to a missing or non-executable wrapper.
        if enabling && app.dialog.is_none() && app.editable(i) && app.plan.script_required {
            app.review(Origin::Script);
        }
    }
    let Some(Dialog::Review { plan, .. }) = &app.dialog else {
        return Ok(json!({"changes": []}));
    };
    let changes = plan
        .changes
        .iter()
        .map(|c| {
            json!({
                "folder": c.id.folder(), "title": c.title, "file": c.file, "before": c.old, "after": c.new,
                "effect": c.effect, "affects": c.affects, "copied": c.copied, "moves": c.moves
            })
        })
        .collect::<Vec<_>>();
    if !apply {
        return Ok(json!({"changes": changes, "blocked": app.blocked.as_ref().map(blocked_text)}));
    }
    app.confirm();
    if let Some(Dialog::Review { error: Some(error), .. }) = &app.dialog {
        return Err(error.clone());
    }
    let report = app.last.as_ref().ok_or_else(|| app.notice.clone().unwrap_or_else(|| "Review expired".into()))?;
    let rows = report
        .rows
        .iter()
        .map(|r| {
            json!({
                "what": r.what, "detail": r.detail, "failed": r.outcome == Outcome::Failed
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"changes": changes, "rows": rows, "changed": report.changed(), "failed": report.failed(),
              "error": (report.failed() > 0).then_some("Not all Prism changes succeeded. Inspect rows.")}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    fn fixture(flags: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let prism = root.path().join(".local/share/PrismLauncher");
        fs::create_dir_all(prism.join("instances/Pack")).unwrap();
        fs::write(prism.join("instances/Pack/instance.cfg"), "[General]\nname=Fancy Pack\n").unwrap();
        let command = format!("WrapperCommand={}/.local/bin/prism-sandbox{flags}\n", root.path().display());
        fs::write(prism.join("prismlauncher.cfg"), command).unwrap();
        root
    }

    fn call(home: &Path, args: &[&str]) -> Reply {
        let mut app = App::new(home, home);
        app.proc = home.join("proc");
        execute(&mut app, args)
    }

    #[test]
    fn malformed_or_unconfirmed_actions_never_write() {
        let root = fixture("");
        let home = root.path();
        for args in [
            &["--json", "set", "Pack", "online=true"][..],
            &["--json", "--apply", "plan", "setup"],
            &["--json", "--apply", "set", "Pack", "audio=1"],
            &["--json", "--apply", "set", "Pack", "audio=true", "audio=false"],
            &["--json", "--apply", "set", "Pack", "allow=[\"unknown\"]"],
            &["--json", "--apply", "set", "Pack", "allow=[\"ssh\",\"ssh\"]"],
            &["--json", "--apply", "set", "Pack", r#"mounts=[{"path":"/proc","writable":true}]"#],
            &["--json", "--apply", "set", "Pack", "keep_saves=true", "typo=true"],
            &["--json", "--apply", "profile", "create", "Multiplayer"],
            &["--json", "--apply", "check", "../Pack", "on"],
            &["--json", "plan", "enable", "Fancy Pack"],
            &["--json", "disable", "Pack"],
        ] {
            assert!(call(home, args).is_err(), "{args:?}");
        }
        assert!(!home.join("prism-sandbox").exists());
        assert!(!home.join(".local/bin").exists());
    }

    #[test]
    fn check_plans_report_incompatible_or_blocked_without_installation() {
        let root = fixture("");
        let home = root.path();
        let plan = call(home, &["--json", "plan", "check", "Pack", "on"]).unwrap();
        assert_eq!(plan["available"], false);
        assert!(plan["error"].is_string());
        let mut app = App::new(home, home);
        app.blocked = Some(Blocked::Running);
        let plan = execute(&mut app, &["--json", "plan", "check", "Pack", "off"]).unwrap();
        assert_eq!(plan["error"], blocked_text(&Blocked::Running));
        assert_eq!(plan["blocked"], plan["error"]);
        assert!(!home.join(".local/share/PrismLauncher/instances/Pack/minecraft/mods").exists());
        let verify = call(home, &["--json", "verify", "Pack"]).unwrap();
        assert_eq!(verify["integrity"]["verified"], verify["error"].is_null());
    }

    #[test]
    fn plans_and_writes_preserve_legacy_settings_and_command_only_grants() {
        let root = fixture(" --online");
        let home = root.path();
        let file = home.join("prism-sandbox/instances.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let old = r#"{"Pack":{"keep_saves":true,"online":false,"audio":false}}"#;
        fs::write(&file, old).unwrap();
        let plan = call(home, &["--json", "plan", "set", "Pack", "audio=true"]).unwrap();
        assert_eq!(plan["granted"]["online"], true);
        assert_eq!(plan["after"]["online"], false);
        assert_eq!(fs::read_to_string(&file).unwrap(), old);
        assert!(call(home, &["--json", "--apply", "set", "Pack", "online=false"]).is_err());
        call(home, &["--json", "--apply", "set", "Pack", "audio=true"]).unwrap();
        let value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(value["Pack"], json!({"keep_saves":true, "online":false, "audio":true}));
    }

    #[test]
    fn profile_round_trip_and_apply_do_not_interpret_paths() {
        let root = fixture("");
        let home = root.path();
        let path = home.join("mod $(false) = files");
        fs::create_dir(&path).unwrap();
        let mounts = format!("mounts={}", json!([{"path": path, "writable": true}]));
        let create = ["--json", "--apply", "profile", "create", "Custom", "allow=[\"ssh\"]", &mounts];
        call(home, &create).unwrap();
        assert!(call(home, &create).is_err());
        call(home, &["--json", "--apply", "profile", "update", "Custom", "online=true"]).unwrap();
        let show = call(home, &["--json", "profile", "show", "Custom"]).unwrap();
        assert_eq!(show["policy"]["mounts"][0]["path"], json!(path));
        assert_eq!(show["policy"]["allow"], json!(["ssh"]));
        assert_eq!(show["policy"]["online"], true);
        call(home, &["--json", "--apply", "profile", "apply", "Custom", "Pack"]).unwrap();
        call(home, &["--json", "--apply", "profile", "delete", "Custom"]).unwrap();
        assert!(call(home, &["--json", "profile", "show", "Custom"]).is_err());
        let pack = call(home, &["--json", "show", "Pack"]).unwrap();
        assert_eq!(pack["instance"]["settings"], show["policy"]);
    }

    #[test]
    fn setup_and_local_reviews_only_apply_selected_changes() {
        let root = fixture("");
        let home = root.path();
        let script = home.join(".local/bin/prism-sandbox");
        let plan = call(home, &["--json", "plan"]).unwrap();
        assert_eq!(plan["changes"][0]["file"], json!(script));
        let enable = call(home, &["--json", "plan", "enable", "Pack"]).unwrap();
        assert_eq!(enable["changes"][0]["file"], json!(script));
        assert!(!script.exists());
        call(home, &["--json", "--apply", "setup"]).unwrap();
        assert_eq!(fs::read_to_string(&script).unwrap(), crate::prism::WRAPPER);
        call(home, &["--json", "plan", "disable", "Pack"]).unwrap();
        let list = call(home, &["--json", "list"]).unwrap();
        assert_eq!(list["instances"][0]["guard"], "global");
        call(home, &["--json", "--apply", "disable", "Pack"]).unwrap();
        let info = call(home, &["--json", "diagnose", "Pack"]).unwrap();
        assert_eq!(info["instances"][0]["guard"], "exposed");
        assert!(info["instances"][0]["granted"].is_null());
        call(home, &["--json", "--apply", "enable", "Pack"]).unwrap();
        let pack = call(home, &["--json", "show", "Pack"]).unwrap();
        assert_eq!(pack["instance"]["guard"], "own");
    }
}
