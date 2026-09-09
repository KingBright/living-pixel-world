//! Compile with rustc tools/validate.rs -o lpw-validate, then run from the repository root.
//! Captures real command outcomes; a missing tool or failed command cannot produce a passing report.
use std::{env,fs,path::PathBuf,process::{Command,ExitCode}};
fn quote(s:&str)->String {let mut out=String::from("\"");for c in s.chars(){match c{'"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),'\n'=>out.push_str("\\n"),'\r'=>out.push_str("\\r"),'\t'=>out.push_str("\\t"),c if c<' '=>out.push_str(&format!("\\u{:04x}",c as u32)),_=>out.push(c)}}out.push('"');out}
fn main()->ExitCode {match run(){Ok(true)=>ExitCode::SUCCESS,Ok(false)=>ExitCode::FAILURE,Err(e)=>{eprintln!("Validation runner: {e}");ExitCode::FAILURE}}}
fn run()->std::io::Result<bool> {
    let args:Vec<_>=env::args().skip(1).collect();let native=args.iter().any(|x|x=="--native");
    if args.iter().any(|x|x!="--native") {return Err(std::io::Error::other("only --native is supported"));}
    if !PathBuf::from("Cargo.toml").exists(){return Err(std::io::Error::other("run at the repository root"));}
    let dir=PathBuf::from("out/validation");fs::create_dir_all("out")?;fs::create_dir(&dir)?;
    let mut commands:Vec<(&str,Vec<&str>)>=vec![
        ("toolchain",vec!["--version"]),
        ("build",vec!["build","--workspace","--locked","--offline"]),
        ("tests",vec!["test","--workspace","--locked","--offline","--no-fail-fast"]),
        ("release-tests",vec!["test","--release","--workspace","--locked","--offline","--no-fail-fast"]),
        ("lint",vec!["clippy","--workspace","--all-targets","--locked","--offline"]),
        ("format",vec!["fmt","--all","--","--check"]),
        ("bridge-outcomes",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/bridge-outcomes.lpw","--scenario","river-crossing","--size","1024","--radius","0"]),
        ("irrigation-outcomes",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/irrigation-outcomes.lpw","--scenario","dry-fields","--size","1024","--radius","0"]),
        ("bridge-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/bridge-outcomes.lpwr"]),
        ("irrigation-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/irrigation-outcomes.lpwr"]),
        ("experience-queries",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/experience-queries.lpw","--scenario","dry-fields","--size","1024","--radius","0"]),
        ("experience-query-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/experience-queries.lpwr"]),
        ("experience-wait",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/experience-wait.lpw","--scenario","dry-fields","--size","1024","--radius","0"]),
        ("experience-wait-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/experience-wait.lpwr"]),
        ("workshop-player",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/workshop-player.lpw","--size","1024","--radius","0"]),
        ("workshop-player-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/workshop-player.lpwr"]),
        ("workshop-cancel",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/workshop-cancel.lpw","--size","1024","--radius","0"]),
        ("workshop-cancel-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/workshop-cancel.lpwr"]),
        ("workshop-npc",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/workshop-npc.lpw","--size","1024","--radius","0"]),
        ("workshop-npc-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/workshop-npc.lpwr"]),
        ("local-life-fuel",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/local-life-fuel.lpw","--scenario","assets/scenarios/autumn-orders.tsv","--size","1024","--radius","0"]),
        ("local-life-fuel-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/local-life-fuel.lpwr"]),
        ("local-life-cancel",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/local-life-cancel.lpw","--scenario","assets/scenarios/autumn-orders.tsv","--size","1024","--radius","0"]),
        ("local-life-cancel-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/local-life-cancel.lpwr"]),
        ("local-life-material",vec!["run","--release","--locked","--offline","-p","world_cli","--","run","examples/local-life-material.lpw","--scenario","assets/scenarios/repair-orders.tsv","--size","1024","--radius","0"]),
        ("local-life-material-replay",vec!["run","--release","--locked","--offline","-p","world_cli","--","replay","out/local-life-material.lpwr"]),
    ];
    if native {
        if !PathBuf::from("apps/world_client/Cargo.lock").exists() {
            commands.push(("native-lock-bootstrap",vec!["generate-lockfile","--manifest-path","apps/world_client/Cargo.toml"]));
        }
        commands.extend([
        ("native-format",vec!["fmt","--manifest-path","apps/world_client/Cargo.toml","--","--check"]),
        ("native-build",vec!["build","--locked","--manifest-path","apps/world_client/Cargo.toml"]),
        ("native-audio-build",vec!["build","--locked","--manifest-path","apps/world_client/Cargo.toml","--features","audio"]),
        ("native-smoke",vec!["run","--locked","--manifest-path","apps/world_client/Cargo.toml","--","--smoke","out/validation/native","--size","1024","--radius","0"]),
    ]);}
    // Identity is evidence metadata, not a credential and not proof of a clean checkout.
    let commit=Command::new("git").args(["rev-parse","HEAD"]).output().ok().filter(|o|o.status.success()).map(|o|String::from_utf8_lossy(&o.stdout).trim().to_owned());
    fs::write(dir.join("environment.json"),format!("{{\"os\":{},\"arch\":{},\"git_commit\":{},\"runtime_version\":8,\"authoring_release\":\"0.9.0\"}}",quote(env::consts::OS),quote(env::consts::ARCH),commit.map_or("null".into(),|s|quote(&s))))?;
    let mut records=Vec::new();let mut all=true;
    for (name,args) in commands {
        let argv=args.iter().map(|x|quote(x)).collect::<Vec<_>>().join(",");eprintln!("Running {name}: cargo {}",args.join(" "));
        match Command::new("cargo").args(&args).output() {
            Ok(output)=>{
                fs::write(dir.join(format!("{name}.stdout.log")),&output.stdout)?;fs::write(dir.join(format!("{name}.stderr.log")),&output.stderr)?;
                let pass=output.status.success();all&=pass;
                records.push(format!("{{\"name\":{},\"program\":\"cargo\",\"args\":[{}],\"started\":true,\"passed\":{},\"exit_code\":{}}}",quote(name),argv,pass,output.status.code().map_or("null".into(),|c|c.to_string())));
            }
            Err(e)=>{all=false;records.push(format!("{{\"name\":{},\"program\":\"cargo\",\"args\":[{}],\"started\":false,\"passed\":false,\"error\":{}}}",quote(name),argv,quote(&e.to_string())));}
        }
        fs::write(dir.join("report.json"),format!("{{\"finished\":false,\"commands\":[{}]}}",records.join(",")))?;
    }
    fs::write(dir.join("report.json"),format!("{{\"finished\":true,\"passed\":{},\"native_requested\":{},\"commands\":[{}]}}",all,native,records.join(",")))?;
    Ok(all)
}
