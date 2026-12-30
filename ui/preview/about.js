/** What the host knows of the app. The components are real: those in the Windows program on 2026-12-27. */
const COMPONENTS = `
base64 | 0.23.1 | MIT OR Apache-2.0
base64ct | 1.8.3 | Apache-2.0 OR MIT
bytes | 1.12.1 | MIT
der | 0.8.2 | Apache-2.0 OR MIT
http | 1.5.0 | MIT OR Apache-2.0
httparse | 1.10.1 | MIT OR Apache-2.0
itoa | 1.0.18 | MIT OR Apache-2.0
log | 0.4.34 | MIT OR Apache-2.0
memchr | 2.8.3 | Unlicense OR MIT
native-tls | 0.2.18 | MIT OR Apache-2.0
pem-rfc7468 | 1.0.0 | Apache-2.0 OR MIT
percent-encoding | 2.3.2 | MIT OR Apache-2.0
rustls-pki-types | 1.15.1 | MIT OR Apache-2.0
schannel | 0.1.30 | MIT
serde_core | 1.0.230 | MIT OR Apache-2.0
serde_json | 1.0.157 | MIT OR Apache-2.0
ureq | 3.5.0 | MIT OR Apache-2.0
ureq-proto | 0.6.5 | MIT OR Apache-2.0
utf8-zero | 0.8.1 | MIT OR Apache-2.0
windows-link | 0.2.1 | MIT OR Apache-2.0
windows-sys | 0.61.2 | MIT OR Apache-2.0
zeroize | 1.9.1 | Apache-2.0 OR MIT
zmij | 1.0.23 | MIT
`;

export const ABOUT = {
  version: "0.1.0",
  license: "GPL-3.0-only",
  copyright: "Copyright © 2026 Sived80",
  components: COMPONENTS.trim().split("\n").map((line) => {
    const [name, version, license] = line.split(" | ");
    return { name, version, license };
  }),
};
