# Studio and security

## Launch

```sh
cargo run --release -p qubit-studio
```

`qubit-studio` binds `127.0.0.1` with port 0 (an ephemeral port), generates a
256-bit token from `/dev/urandom`, prints a URL such as:

```
http://127.0.0.1:53142/?token=<random>
```

and asks the operating system to open the default browser. Environment
overrides are available for headless tests:

- `QUBIT_PORT` — fixed port,
- `QUBIT_TOKEN` — fixed token,
- `QUBIT_NO_OPEN` — do not launch a browser.

The Studio itself has no terminal UI. After launch the user only interacts with
the browser.

## Embedded assets

`assets/index.html`, `assets/style.css` and `assets/app.js` are compiled into the
binary with `include_str!`. There is no filesystem lookup, npm runtime, CDN,
external font or image request. The favicon is inline SVG. The page works with
the network adapter disabled except for the loopback socket.

## Authentication

Every route requires the token, supplied by any of:

- `X-Qubit-Token: <token>` header,
- `?token=<token>` query parameter,
- `qubit_token=<token>` cookie.

The index response sets:

```
Set-Cookie: qubit_token=<token>; HttpOnly; SameSite=Strict; Path=/
```

Token comparison is length-checked and byte-wise constant-time. API calls from
the UI include the header. `EventSource` uses the query token because it cannot
set custom headers; the cookie also works.

The token is removed from the visible address bar by the UI after boot, but
remains in page memory for API calls. Reloading the page after the URL has been
cleaned relies on the cookie.

## Network policy

- Listener binds IPv4 loopback only.
- Accepted peers are checked for loopback.
- Max 32 concurrent connections; excess gets HTTP 503.
- One request per connection; pipelining is rejected.
- `Connection: close` is sent.
- Read/write timeout is 10 seconds.
- SSE streams are closed after 60 seconds.

## Request limits

| Item | Limit |
|---|---:|
| Header block | 64 KiB |
| Header count | 64 |
| Request body | 1 MiB |
| JSON body | 2 MiB |
| Query pairs | 32 |
| Path | 512 chars |
| Content-Length | 1 MiB |

Chunked transfer encoding, duplicate `Content-Length`, GET bodies, malformed
percent escapes and control characters are rejected. Header names are
restricted to ASCII alphanumerics, `-` and `_`.

## Response headers

Every response includes:

```
Cache-Control: no-store
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
Content-Security-Policy: default-src 'self'; script-src 'self';
  style-src 'self' 'unsafe-inline'; connect-src 'self';
  img-src 'self' data:; base-uri 'none'; form-action 'none';
  frame-ancestors 'none'
```

Responses are closed after one request. No CORS headers are sent; the Studio is
same-origin only. Extra header names/values are stripped of CR/LF/NUL before
serialization to prevent response splitting.

## UI layout

- **Palette** — single-qubit, multi-qubit and classical operations; angle input.
- **Circuit** — SVG wires, gate chips, control/target symbols, measurement boxes,
  barrier lines, column hit targets.
- **Transport** — step slider and previous/next controls over the trace.
- **Run strip** — shots, seed and trace capture.
- **Inspector** — State, Histogram, QASM, Noise and Checks tabs.

The composer supports click placement. A one-qubit gate places immediately. A
multi-qubit tool collects distinct wires (control(s), then target for CX/CCX).
Erase mode removes gates. Undo stores up to 60 circuit snapshots in browser
memory.

## SSE job flow

1. UI posts the circuit to `/api/jobs`.
2. Server creates a bounded job and starts a worker thread.
3. Worker emits progress, result and done events.
4. UI opens `EventSource` on `/api/events?id=...`.
5. Server streams `data: <json>` messages and closes after done.
6. The final result is rendered; the stream is closed by the client.

Jobs retain at most 512 events and 64 jobs. Finished jobs expire after two
minutes. Events are stored in memory only.

## Accessibility and fallbacks

- Buttons have titles/labels; SVG has an accessible label and titles per gate.
- Focus styles are visible on inputs and tabs.
- Reduced-motion preference disables transitions.
- Playwright runs headless Chromium; the same build works in other modern
  browsers that support `EventSource`, `fetch`, Canvas and inline SVG.
- If a browser cannot be opened automatically, the URL is printed and also
  reported on stderr.

## Threat model

Qubit assumes a single local user. It defends against malicious local web pages
guessing the token, cross-origin reads, malformed HTTP/JSON/QASM, oversized
requests, response splitting and accidental unbounded allocation. It does not
defend against a malicious process already running as the same OS user, which
could read process memory or the terminal output.
