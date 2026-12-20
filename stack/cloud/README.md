# cloud

Ships a stack app as a container. [`Containerfile`](Containerfile) tests and builds the [`notes`](../notes/README.md) example in a pinned Rust image, then puts the one static binary in an empty (`scratch`) image: about 300 KB, with no shell, libc or package manager, run as `nobody`. Tracking: [#70](https://github.com/openrattleorg/rattle/issues/70).

```sh
docker build -f stack/cloud/Containerfile -t notes .
docker run --rm --read-only -p 8080:8080 notes
stack/cloud/smoke.sh notes   # what CI checks
```

| Check in `smoke.sh` | Why |
|---|---|
| `/health`, add a note, list it, page shows it escaped, bad body gets 400 | The app works over a real network, in the real image |
| Runs read-only with every capability dropped | The app needs no disk and no privilege |
| Image user is `65534:65534` | Never root |
| Image under 5 MB | Nothing but the binary crept in |

CI (`.github/workflows/stack-cloud.yml`) builds and smoke-tests on free GitHub runners for Linux x86-64 and arm64 whenever `stack/` changes. Nothing is pushed to a registry yet.

The app reads `PORT` (default 8080), as Cloud Run, Fly.io, Railway and most container hosts set it, so the image runs there unchanged.

To get a `fly.toml`, a Cloud Run service or a Kubernetes manifest for the image, use [`deploy`](../deploy/README.md).

It speaks plain HTTP. Those hosts end TLS in front of the container, so keep the container's own port off the public network. If you run the image yourself, put a proxy in front and publish the port to this machine only, `-p 127.0.0.1:8080:8080`: see [HTTPS](../server/README.md#https).

To bump the Rust image, take the new tag's index digest (`docker buildx imagetools inspect rust:TAG`) and update the `FROM` line; the edition 2024 crates need Rust 1.85 or newer.
