// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0
//! `deploy HOST NAME IMAGE`: writes the deploy file for HOST (`fly`,
//! `cloud-run` or `kubernetes`) to standard output.

use deploy::{cloud_run, fly, kubernetes, App};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [host, name, image] = args.as_slice() else {
        eprintln!("usage: deploy fly|cloud-run|kubernetes NAME IMAGE");
        std::process::exit(2);
    };
    let app = match App::new(name, image) {
        Ok(app) => app,
        Err(e) => {
            eprintln!("deploy: {e:?}");
            std::process::exit(2);
        }
    };
    let text = match host.as_str() {
        "fly" => fly::fly_toml(&app),
        "cloud-run" => cloud_run::service_yaml(&app),
        "kubernetes" => kubernetes::manifest_yaml(&app),
        _ => {
            eprintln!("deploy: unknown host {host}");
            std::process::exit(2);
        }
    };
    print!("{text}");
}
