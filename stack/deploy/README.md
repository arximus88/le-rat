# deploy

Deploy files for common container hosts, written from one description of the app: Fly.io's `fly.toml`, a Cloud Run service and a Kubernetes Deployment with its Service. Pair it with the image from [`cloud`](../cloud/README.md). Tracking: [#286](https://github.com/openrattleorg/rattle/issues/286).

```sh
stack/test.sh deploy                       # builds $STACK_OUT/deploy too
$STACK_OUT/deploy fly notes ghcr.io/you/notes:1.0 > fly.toml && fly deploy
$STACK_OUT/deploy cloud-run notes ghcr.io/you/notes:1.0 > service.yaml && gcloud run services replace service.yaml
$STACK_OUT/deploy kubernetes notes ghcr.io/you/notes:1.0 | kubectl apply -f -
```

From code, set more than the defaults (port 8080, `/health`, 256 MB, one to three instances):

```rust
use deploy::{fly, App};
let app = App::new("notes", "ghcr.io/you/notes:1.0")?.instances(0, 5)?.region("ams")?;
std::fs::write("fly.toml", fly::fly_toml(&app))?;
```

| Each file | Why |
|---|---|
| Names the image, gives the app `PORT`, and probes the health path | The host only sends traffic to a healthy instance |
| Kubernetes: non-root user 65534, read-only root, every capability dropped, no service-account token | The host runs whatever the pod asks for, so the manifest asks for the least |
| Fly and Cloud Run: TLS ends in front, `min 0` lets them stop when idle | These hosts run the image's own user, which `cloud` makes non-root |
| A name, image, path or region that could break out of its place is refused | Nothing from a caller can add a key to the file |
| Every name, image, path and region is written in double quotes | YAML would read a bare `true`, `null` or `12345` as a boolean, null or number, and refuse a bare `-` or `x:` |

No file here ever holds a secret. Keep secrets in the host (`fly secrets`, Secret Manager, a Kubernetes Secret).

## Run the tests

```sh
stack/test.sh deploy
```
