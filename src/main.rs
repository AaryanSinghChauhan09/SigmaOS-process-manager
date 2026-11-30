//! sigma-pm — SigmaOS process manager CLI
#![forbid(unsafe_code)]
//! Supervised process registry backed by `sigmaos_process_manager`.
//! State persists as JSON under `$XDG_STATE_HOME/sigmaos/process-manager.json`.

use sigmaos_process_manager::{ProcessManager, ProcessSpec, RestartPolicy};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::exit;

fn state_path() -> PathBuf {
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let mut p = env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"));
            p.push(".local/state");
            p
        });
    base.join("sigmaos/process-manager.json")
}

fn load() -> ProcessManager {
    let mut pm = ProcessManager::new();
    if let Ok(text) = fs::read_to_string(state_path()) {
        if let Ok(records) =
            serde_json::from_str::<Vec<sigmaos_process_manager::ProcessRecord>>(&text)
        {
            pm.restore(records);
        }
    }
    pm
}

fn save(pm: &ProcessManager) -> Result<(), String> {
    let path = state_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&pm.records()).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn usage() -> ! {
    eprintln!("usage: sigma-pm <command> [args]");
    eprintln!("commands:");
    eprintln!("  list                                        list registered processes");
    eprintln!("  register <name> <cmd> [args...] [--policy never|always|onfailure] [--max N]");
    eprintln!("  start <name>                                mark process running");
    eprintln!("  status <name>                               show process state");
    eprintln!("  exit <name> <code>                          report process exit (applies restart policy)");
    eprintln!("  status-all                                  summary counts");
    exit(2);
}

fn parse_policy(s: &str) -> Result<RestartPolicy, String> {
    match s {
        "never" => Ok(RestartPolicy::Never),
        "always" => Ok(RestartPolicy::Always),
        "onfailure" | "on-failure" => Ok(RestartPolicy::OnFailure),
        other => Err(format!("invalid policy '{other}' (never|always|onfailure)")),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    let mut pm = load();
    let result: Result<(), String> = (|| {
        match args[0].as_str() {
            "list" => {
                let records = pm.records();
                if records.is_empty() {
                    println!("no processes registered");
                } else {
                    for r in &records {
                        println!(
                            "{}  state={:?}  restarts={}  cmd={} {}",
                            r.spec.name,
                            r.state,
                            r.restart_count,
                            r.spec.command,
                            r.spec.args.join(" ")
                        );
                    }
                }
            }
            "register" => {
                // sigma-pm register <name> <cmd> [args...] [--policy P] [--max N]
                if args.len() < 3 {
                    return Err(
                        "usage: sigma-pm register <name> <cmd> [args...] [--policy P] [--max N]"
                            .into(),
                    );
                }
                let name = args[1].clone();
                let command = args[2].clone();
                let mut policy = RestartPolicy::OnFailure;
                let mut max_restarts: u32 = 3;
                let mut positional: Vec<String> = Vec::new();
                let mut i = 3;
                while i < args.len() {
                    match args[i].as_str() {
                        "--policy" => {
                            i += 1;
                            if i >= args.len() {
                                return Err("--policy requires a value".into());
                            }
                            policy = parse_policy(&args[i])?;
                        }
                        "--max" => {
                            i += 1;
                            if i >= args.len() {
                                return Err("--max requires a value".into());
                            }
                            max_restarts = args[i]
                                .parse()
                                .map_err(|_| "invalid --max value".to_string())?;
                        }
                        other => positional.push(other.to_string()),
                    }
                    i += 1;
                }
                pm.register(ProcessSpec {
                    name: name.clone(),
                    command,
                    args: positional,
                    restart_policy: policy,
                    max_restarts,
                })
                .map_err(|e| e.to_string())?;
                save(&pm)?;
                println!("registered {}", name);
            }
            "start" => {
                if args.len() != 2 {
                    return Err("usage: sigma-pm start <name>".into());
                }
                pm.start(&args[1]).map_err(|e| e.to_string())?;
                save(&pm)?;
                println!("{} -> Running", args[1]);
            }
            "status" => {
                if args.len() != 2 {
                    return Err("usage: sigma-pm status <name>".into());
                }
                let state = pm.state(&args[1]).map_err(|e| e.to_string())?;
                let restarts = pm.restart_count(&args[1]).map_err(|e| e.to_string())?;
                println!("{}: {:?} (restarts: {})", args[1], state, restarts);
            }
            "exit" => {
                if args.len() != 3 {
                    return Err("usage: sigma-pm exit <name> <code>".into());
                }
                let code: i32 = args[2]
                    .parse()
                    .map_err(|_| "invalid exit code".to_string())?;
                let state = pm.report_exit(&args[1], code).map_err(|e| e.to_string())?;
                save(&pm)?;
                println!("{} -> {:?}", args[1], state);
            }
            "status-all" => {
                let records = pm.records();
                let running = records
                    .iter()
                    .filter(|r| matches!(r.state, sigmaos_process_manager::ProcessState::Running))
                    .count();
                let failed = records
                    .iter()
                    .filter(|r| {
                        matches!(
                            r.state,
                            sigmaos_process_manager::ProcessState::Failed { .. }
                        )
                    })
                    .count();
                println!(
                    "total={} running={} failed={}",
                    records.len(),
                    running,
                    failed
                );
            }
            other => return Err(format!("unknown command: {other}")),
        }
        Ok(())
    })();
    match result {
        Ok(()) => {}
        Err(e) => {
            eprintln!("sigma-pm: {e}");
            if e.starts_with("unknown command") {
                usage();
            }
            exit(1);
        }
    }
}
