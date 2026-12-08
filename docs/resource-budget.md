# Resource Budget & Empirical Celeron N4020 Measurements

Measured directly on the target **Intel Celeron N4020 (2C/2T, 7.57 GiB RAM, 0 B swap, Arch Linux)** development host during Stage 6 automated benchmarking (`tests/stage6_security_and_benchmark_tests.rs`):

| Metric | Measured Value (Unoptimized Debug Profile, `19,913` Live Packages) | Design Principle |
|---|---|---|
| **Background Daemon RAM (App Closed)** | **`0 B`** (`0` background processes) | Zero resident daemon; Polkit helper exits immediately after transaction. |
| **Idle Recurring GLib Timers** | **`0`** (`active_idle_timer_count() == 0`) | Event pump runs only while an operation is actively in flight. |
| **Curated Catalog Parse + Validation** | **`~6.1 ms`** (`6,056 µs` for 26 multi-source apps across 14 categories) | Zero network I/O on startup. |
| **Warm Disk Cache Load (Flatpak `3,000+` apps)** | **`~335 ms`** debug (`< 80 ms` release) | `(mtime, size)` state-fingerprinted JSON cache (`0` subprocess spawns when unchanged). |
| **Hybrid Merge (`19,913` Live Flathub + Arch Entries)** | **`~233 ms`** debug | Single-pass hash lookup + slug deduplication. |
| **In-Memory 7-Tier Search (`"firefox"` across `19,913` items)** | **`~17.1 ms`** debug (`17,081 µs`, `< 3 ms` release) | Pre-normalized lowercase tokens + paginated top-40 widget rendering. |
| **Process `VmRSS` Holding Full `19,913`-Package Index** | **`~83.4 MiB`** (`85,452 kB`) | Zero DOM XML tree retention (`quick-xml` streaming skips non-default `xml:lang` blocks). |
