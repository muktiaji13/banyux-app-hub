# Offline Behavior

BANYUX App Hub opens and functions cleanly without internet connectivity:

1. **Bundled Catalog Fallback:** `catalog/apps.json` is both embedded in the binary and installed under `/usr/share/banyux-app-hub/catalog/apps.json`.
2. **Local Metadata Indexing:** Local package manager databases (`/var/lib/apt/lists`, `/var/lib/dpkg/status`, `/var/lib/flatpak/appstream`, `/var/lib/pacman`) and `~/.cache/banyux-app-hub/*.json` are read from disk with zero network queries per keystroke.
3. **Honest Availability Gating:** If a curated catalog source is not confirmed in local repository metadata, its status displays `Unavailable in Active Repos` (`SourceAvailability::UnavailableInRepositories`) and disables **Install** rather than pretending the package can be installed offline.
4. **Clear Network Failure Classification:** Mirror `404` or DNS resolution failures during active downloads surface as `AppHubError::NetworkError` inside the Queue card without marking the package installed.
