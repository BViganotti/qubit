# Security policy

## Reporting

Qubit is a local developer tool. If you find a vulnerability in the Studio
server, parsers or simulator, open a private security report on the repository
or contact the maintainer listed there. Do not include real tokens or private
circuits in a public issue.

## Supported versions

The current `0.1.x` line is the supported line. There are no LTS branches.

## Design summary

- Listener binds `127.0.0.1` only and rejects non-loopback peers.
- A 256-bit random token is required by every route.
- Token can be supplied by header, query or HttpOnly `SameSite=Strict` cookie.
- Token comparison is constant-time.
- Request headers/body, JSON, QASM, shots, trace steps, noise events and jobs
  all have hard caps.
- Chunked bodies, duplicate `Content-Length`, GET bodies, path traversal and
  control characters are rejected.
- Response headers include CSP, `nosniff`, `no-referrer`, `no-store` and close
  the connection.
- Header values are stripped of CR/LF/NUL before serialization.
- No external assets, scripts, fonts, CDNs or network calls at runtime.

## Out of scope

- A malicious process running as the same operating-system user.
- Browser extensions that can read page memory.
- Denial of service by a local process that can connect repeatedly; the server
  caps concurrent connections but does not rate-limit across time.
- Side-channel attacks on floating-point timing. This is a simulator, not a
  cryptographic implementation. Noise and measurement randomness are for
  reproducibility, not secrecy.
- Tokens printed to a terminal/scrollback, or shared screenshots of the launch
  URL.

## Hardening checklist for deployments

Qubit is not designed for multi-user or remote deployment. Do not expose the
port publicly, do not bind `0.0.0.0`, and do not reverse-proxy it. If you fork
it, keep the loopback check, token auth, body caps and CSP.

## Dependency policy

The workspace contains no third-party Rust crates. `Cargo.lock` should list only
workspace packages. The Playwright test directory has a development-only npm
dependency, which is not compiled into or required by the product.

## Secret handling

The token is generated per process from `/dev/urandom` with a process-unique
fallback. It is not written to disk by the server. `QUBIT_TOKEN` exists for
headless tests; do not set it for daily use. The browser URL is printed to
stdout so the user can open it; stdout is not scrubbed.

## Verification commands

```sh
cargo test --workspace
cargo run --release -p qubit-fuzz -- 100000
cd tests/playwright && npx playwright test
```

Coverage of the security-sensitive server paths is in `server::tests` and
`tests/studio_headless.rs`.
