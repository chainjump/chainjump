# Attribution

Chainjump source files are licensed under GPL-3.0-only unless a file states
otherwise. The complete license text is in `LICENSE`.

The guest links the adjacent `randomx-sp1` library, also GPL-3.0-only, at the
revision recorded in `docs/PROVENANCE.md`. That project incorporates and credits
RandomX, Argon2, Berkeley SoftFloat, and other upstream work in its own
`ATTRIBUTION.md` and retained license files. Those notices remain applicable to
the linked guest artifact.

Monero-format behavior and test vectors are derived from the Monero project at
the pinned commit recorded in `docs/PROVENANCE.md`. Monero source is distributed
under its upstream licenses; the fixture values in this repository are used for
compatibility testing.

The vendored `lib/forge-std` test and scripting library is forge-std 1.16.1,
licensed under Apache-2.0 OR MIT. Its `LICENSE-APACHE` and `LICENSE-MIT` files are
retained in that directory. forge-std is not linked into the deployed runtime
except where the deployment script uses development-only scripting helpers.

Rust crate dependencies and their exact versions are enumerated in `Cargo.lock`.
Their respective upstream license terms continue to apply.
The directly used `num-bigint` 0.4.8 crate is licensed under MIT OR Apache-2.0.
