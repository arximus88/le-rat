//! Each host's file, refused values and stable output.

use crate::{cloud_run, fly, kubernetes, App, DeployError};

fn notes() -> App {
    App::new("notes", "ghcr.io/openrattleorg/notes:1.0").unwrap()
}

#[test]
fn each_file_names_the_image_port_and_health_path() {
    let app = notes().port(9000).unwrap().health("/ready").unwrap();
    let files = [fly::fly_toml(&app), cloud_run::service_yaml(&app), kubernetes::manifest_yaml(&app)];
    for file in &files {
        assert!(file.contains("ghcr.io/openrattleorg/notes:1.0"), "{file}");
        assert!(file.contains("9000"), "{file}");
        assert!(file.contains("path: \"/ready\"") || file.contains("path = \"/ready\""), "{file}");
    }
    assert!(files[0].contains("internal_port = 9000\n  force_https = true"));
    assert!(files[1].contains("containerPort: 9000"));
    assert!(files[2].contains("targetPort: 9000"));
}

#[test]
fn kubernetes_runs_without_root_on_a_read_only_root() {
    let m = kubernetes::manifest_yaml(&notes());
    for line in [
        "runAsNonRoot: true",
        "runAsUser: 65534",
        "allowPrivilegeEscalation: false",
        "readOnlyRootFilesystem: true",
        "drop: [\"ALL\"]",
        "automountServiceAccountToken: false",
    ] {
        assert!(m.contains(line), "missing {line}");
    }
    assert!(kubernetes::manifest_yaml(&notes().instances(0, 2).unwrap()).contains("replicas: 1\n"));
}

#[test]
fn scaling_follows_the_instance_limits() {
    let app = notes().instances(0, 5).unwrap();
    assert!(fly::fly_toml(&app).contains("auto_stop_machines = \"stop\""));
    assert!(fly::fly_toml(&app).contains("min_machines_running = 0"));
    let run = cloud_run::service_yaml(&app);
    assert!(run.contains("minScale: \"0\"") && run.contains("maxScale: \"5\""));
    assert!(fly::fly_toml(&notes()).contains("auto_stop_machines = \"off\""));
}

#[test]
fn values_that_could_break_out_are_refused() {
    assert_eq!(App::new("Notes", "x"), Err(DeployError::BadName("Notes".into())));
    assert_eq!(App::new("notes-", "x"), Err(DeployError::BadName("notes-".into())));
    assert_eq!(App::new("1notes", "x"), Err(DeployError::BadName("1notes".into())));
    assert_eq!(App::new(&"a".repeat(64), "x"), Err(DeployError::BadName("a".repeat(64))));
    assert!(App::new(&"a".repeat(63), "x").is_ok());
    assert_eq!(App::new("notes", "x\"\n[env]"), Err(DeployError::BadImage("x\"\n[env]".into())));
    assert_eq!(App::new("notes", ""), Err(DeployError::BadImage("".into())));
    assert_eq!(notes().health("ready"), Err(DeployError::BadPath("ready".into())));
    assert_eq!(notes().health("/a b"), Err(DeployError::BadPath("/a b".into())));
    assert_eq!(notes().port(0), Err(DeployError::BadNumber("port")));
    assert_eq!(notes().instances(3, 2), Err(DeployError::BadNumber("instances")));
    assert_eq!(notes().instances(0, 0), Err(DeployError::BadNumber("instances")));
    assert_eq!(notes().memory_mb(0), Err(DeployError::BadNumber("memory")));
    assert_eq!(notes().region("us central"), Err(DeployError::BadRegion("us central".into())));
}

#[test]
fn the_same_app_gives_the_same_fly_toml() {
    assert_eq!(
        fly::fly_toml(&notes()),
        "app = \"notes\"\nprimary_region = \"iad\"\n\n[build]\n  image = \"ghcr.io/openrattleorg/notes:1.0\"\n\n[env]\n  PORT = \"8080\"\n\n\
         [http_service]\n  internal_port = 8080\n  force_https = true\n  auto_stop_machines = \"off\"\n  auto_start_machines = true\n  min_machines_running = 1\n\n\
         [http_service.concurrency]\n  type = \"requests\"\n  soft_limit = 200\n\n\
         [[http_service.checks]]\n  method = \"GET\"\n  path = \"/health\"\n  interval = \"15s\"\n  timeout = \"2s\"\n  grace_period = \"5s\"\n\n\
         [[vm]]\n  memory = \"256mb\"\n  cpus = 1\n"
    );
}

/// YAML reads a bare `true`, `no`, `null`, `12345` or `1.0` as a boolean,
/// null or number, and refuses a bare `-`, `@x` or a value ending in `:`.
/// Every name, image, path and region the checks let through must reach
/// the host as the same string, so each is written double-quoted.
#[test]
fn yaml_values_stay_strings_whatever_they_look_like() {
    let cases = [("true", "12345", "/1.0", "123"), ("no", "1.0", "/", "1"), ("null", "ghcr.io/x/y:", "/-", "0"), ("n", "@x", "/n", "no"), ("y", "-", "/y", "true")];
    for (name, image, health, region) in cases {
        let app = App::new(name, image).unwrap().health(health).unwrap().region(region).unwrap();
        let run = cloud_run::service_yaml(&app);
        let kube = kubernetes::manifest_yaml(&app);
        for file in [&run, &kube] {
            for line in file.lines() {
                let (key, value) = line.trim_start_matches([' ', '-']).split_once(": ").unwrap_or_default();
                let from_app = ["name", "app", "image", "path", "cloud.googleapis.com/location"].contains(&key);
                if from_app && value != "PORT" {
                    assert!(value.len() > 2 && value.starts_with('"') && value.ends_with('"'), "bare {line} in\n{file}");
                }
            }
            assert!(file.contains(&format!("image: \"{image}\"\n")), "{file}");
            assert!(file.contains(&format!("path: \"{health}\"\n")), "{file}");
        }
        assert!(run.contains(&format!("  name: \"{name}\"\n")), "{run}");
        assert!(run.contains(&format!("cloud.googleapis.com/location: \"{region}\"\n")), "{run}");
        assert_eq!(kube.matches(&format!(": \"{name}\"\n")).count(), 7, "{kube}");
    }
}
