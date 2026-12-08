# Curated Catalog Schema (`catalog/apps.json`)

BANYUX App Hub ships a schema-validated local curated catalog (`schema_version = 1`) containing real audited open-source Linux applications across all 14 canonical categories (`Internet`, `Browser`, `Communication`, `Multimedia`, `Graphics`, `Office`, `Development`, `Education`, `Games`, `System Tools`, `Utilities`, `Security`, `File Management`, `Productivity`).

## Validation Guarantees (`src/catalog/validation.rs`)

- `schema_version` must equal `1`; unknown versions fall back to the compiled-in catalog.
- Every `id` is unique (`[A-Za-z0-9._-]`, `3..=128` bytes).
- `icon` must be a bare theme icon identifier (path separators and `..` are rejected).
- `homepage` and `screenshots` accept `https://` URLs exclusively (`file://`, `http://`, and control characters are rejected).
- Each source specifies `backend` (`apt`, `flatpak`, or `pacman`) and passes per-backend `validate_package_id()`.
- `verified_metadata: true` indicates BANYUX audited the catalog metadata and package mapping; it **never** bypasses live backend availability checks.
