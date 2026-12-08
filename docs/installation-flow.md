# Installation, Removal & Update Workflow

## 1. Install Flow
1. User opens an application and inspects the selected source (`APT`, `Flatpak`, or `Pacman`), package ID, version, and repository/remote.
2. Clicking **Install** displays a confirmation modal disclosing the exact package ID, repository, version, and any transitional-Snap warning.
3. Confirmed jobs enter the serialized `OperationManager` FIFO queue (`Pending -> Preparing -> WaitingForAuthorization -> Downloading -> Installing -> Completed`).
4. On `Completed`, `OperationEvent::BackendMutated` invalidates the backend cache, reloads live package manager state, and updates **Installed Apps** and **App Details** automatically.

## 2. Remove Flow
1. Clicking **Remove** inspects reverse dependencies (`get_details`) and prompts for confirmation.
2. Executes non-destructive removal (`apt-get remove` without `--purge`/`autoremove`; `pacman -R` without `-Rdd`/`-Rns`; `flatpak uninstall`). User files in `$HOME` are never deleted.

## 3. Update Flow
1. **Updates** lists packages where `available_version > installed_version` per backend `vercmp` / `remote-ls --updates`.
2. Users explicitly trigger updates (`apt-get install --only-upgrade` / `apt-get upgrade`, `flatpak update`, or atomic `pacman -Syu` on Arch Linux). Zero silent background upgrades occur.
