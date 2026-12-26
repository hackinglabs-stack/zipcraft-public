# Roadmap

Items move to CHANGELOG.md when done and tested. Nothing here is a promise.

## Next
1. Verify on real machines: Pop!_OS 24.04, Ubuntu 24.04, Windows 10 and 11
   (testers: docs/TESTING.md). Record results per machine.
2. CAB and LZH are read since 0.3.0. Remaining CAB gaps: Quantum
   compression and multi-cabinet sets (rare; both refused with a clear error).
3. RAR: decide between "unsupported" and an optional, separately packaged
   native back end (licence and safety review first).
4. Coverage-guided fuzzing (cargo-fuzz, needs nightly) for every reader, on
   top of the deterministic damaged-input test that already runs in CI.
5. Windows: test the installer on real Windows 10 and 11 (built and tested in
   CI only); code signing (owner's decision and certificate). The `.exe` icon
   and version information are done (0.3.0).
6. Limits adjustable from the interface (the CLI has them since 0.3.0).
7. Names in legacy code pages: CAB and LZH fall back to code page 437;
   Shift-JIS LZH archives would need a decoder (`encoding_rs`) if testers
   ask; AR and TAR names that are not UTF-8 are still shown with U+FFFD.

## Later
- 7Z creation with AES-256 (supported by the back end; needs UI/CLI and tests).
- Restoring modification times and safe permissions on extraction (opt-in).
- WebAssembly build of the engine (no file-system access by default).
- Headless control channel / MCP server: off by default, confined to explicit
  read and write roots, never exposed on the network (see docs/ARCHITECTURE.md).
- Fedora RPM and Arch packages (as ProZipHL).
- Reproducible builds and signed releases (owner's certificates; not before a
  decision).
