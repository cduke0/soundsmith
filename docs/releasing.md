# Releasing Soundsmith

A release is a page on GitHub with the installer and a few other files. Players download the first one by hand. After that, the app finds new releases by itself.

Nothing goes out by accident: the workflows only ever make a **draft**. Players see it when you press **Publish**.

## The next release

1. Merge pull requests into `main`. Their titles say what kind of change they are (see [CONTRIBUTING.md](../CONTRIBUTING.md#titles)), and what players will notice is in `CHANGELOG.md` under `## Next`.
2. GitHub keeps one pull request open called **chore: release 1.1.0**. It has the new version in every file, and `## Next` has become `## 1.1.0`. The version comes from the titles: a `feat` makes it 1.1.0, only `fix` and `perf` make it 1.0.1, and a `!` makes it 2.0.0. Other kinds do not start a release.
3. Read `CHANGELOG.md` in it. To change something, change it on `main`: the branch of this pull request is made again after every push. If its checks fail with "CHANGELOG.md has nothing about 1.1.0", add the text under `## Next` on `main`.
4. If other people's software was added or updated, run `python tools/third-party.py` and merge that first.
5. Merge the pull request. This puts the tag on it and starts the **Release** workflow. It takes a while, because it builds everything from nothing.
6. Open the draft under **Releases**. It should have these files:

   | File | For |
   |---|---|
   | `Soundsmith-1.1.0-setup.exe` | players |
   | `soundsmith-command-line-1.1.0.zip` | the command line |
   | `latest.json` | the app, which reads the newest version and its signature from it |
   | `SHA256SUMS.txt` | checking a download |

   Without `latest.json` nobody gets the update. The run then has a warning about the [update key](#the-update-key).
7. [Try the update](#trying-an-update), then press **Publish**. Leave **Set as the latest release** on. The app only looks at the latest release, never at drafts or pre-releases.

To choose the version yourself, add `"release-as": "1.1.0-beta.1"` to the package in `release-please-config.json`, and take it out again after that release. A version with a `-` in it becomes a pre-release, which the app does not update to.

## The update key

Installed copies only accept a new version that was signed with the update key. The app has the public half in `app/src-tauri/tauri.conf.json` (`pubkey`). The private half is in two places and nowhere else:

- a file that you keep outside of every project, such as `C:\Users\you\.soundsmith-release\update.key`, with a copy somewhere safe, such as a password manager
- the secret `TAURI_SIGNING_PRIVATE_KEY` of the repository. The key has no password. This sets it without showing it:

  ```powershell
  cmd /c "gh secret set TAURI_SIGNING_PRIVATE_KEY --repo owner/name < %USERPROFILE%\.soundsmith-release\update.key"
  ```

If the secret was missing during a release, set it and run the workflow again for that tag, as long as the release is still a draft.

**If you lose it**, installed copies cannot be updated any more. Make a new key with `npx tauri signer generate` in `app/ui`, put its public half in `tauri.conf.json`, release that, and tell everyone to download it by hand once.

**If somebody else gets it**, do the same at once. They could sign a program that every copy accepts, although they would still have to put it on the releases page.

**To change it on purpose**, sign the release that brings the new public half with the old key, and change the secret after it.

## How the app updates

It is all in [`update.rs`](../app/src-tauri/src/update.rs). A few seconds after the start and then every four hours, the app reads `latest.json` from the latest release. If the version in it is newer, it downloads the setup in the background, checks the signature, and shows **Restart to update** in the title bar. The signature also holds the version, so an old setup cannot pass for a new one.

- Pressing the button saves the pack, runs the setup and opens the new version.
- Closing the app does not install anything. The new version goes in at the next start, before the window opens. If that fails twice, only the button tries again.
- Nothing goes in while the app is writing files.
- A copy that did not come from the installer only says that a new version is out, and opens the download page.
- **Settings, Updates** has a switch for all this. When it is off, only **Check now** looks, and only the button installs.

GitHub gets a plain request for a file from it, with `Soundsmith` as the name of the program and nothing else.

If the repository moves later, GitHub sends installed copies on to the new address for as long as nobody makes a new repository at the old one.

## Trying an update

**Before you publish**, on a PC that has the last version: download the setup from the draft, close Soundsmith, and run it the way the app does. It should show a bar, ask nothing, and open the new version with your packs still there.

```powershell
.\Soundsmith-1.1.0-setup.exe /P /UPDATE /R
```

**The whole way**, with a published release: make a copy that thinks it is old. Set `version` in `Cargo.toml` to `0.9.0`, run `npm run tauri build` in `app/ui`, and install the result in a virtual machine or another Windows account. Do not commit that change.

1. Open it. **Restart to update** should be in the title bar soon after. Press it: the new version opens.
2. Install 0.9.0 again, open it, wait for the button, and close the app. When you open it again, the new version goes in first.
3. Start the 0.9.0 program from any other folder. It should only say that a new version is out.

For the first release this is also the only way to try it, because there is nothing older.

## When something is wrong

- **The workflow failed.** Nothing is public. Run the failed jobs again, or **Actions, Release, Run workflow** with the tag. It replaces the files of the draft.
- **The draft is no good.** Delete it, fix the problem on `main`, and release the next version. A number that is skipped does no harm.
- **It is published and broken.** Release a fixed version as soon as you can. Do not move the tag or swap the files. If the fix takes a while, delete the release, so that nobody else gets it. Copies that have downloaded it already may still put it in at their next start. The app never goes back to an older version by itself.
- **To try the workflow**, run it from the Actions page with no tag. The files are kept with the run for two weeks, and nothing is released or signed.

## The workflows

| File in `.github/workflows` | When | What |
|---|---|---|
| `ci.yml` | pull requests, `main`, releases | the checks from [CONTRIBUTING.md](../CONTRIBUTING.md), and that every file has the same version |
| `pr-title.yml` | pull requests | that the title says what kind of change it is |
| `release-please.yml` | `main` | the pull request for the next release; its tag and draft once it is merged |
| `release.yml` | after the one above, a pushed tag, by hand | builds the files and fills the draft |

[`tools/release.py`](../tools/release.py) compares the versions, reads `CHANGELOG.md` and writes `latest.json`. You can run it here too: `python tools/release.py check`.

## Settings on GitHub

Once, for a new repository:

- **Secrets and variables, Actions**: the secret `TAURI_SIGNING_PRIVATE_KEY`.
- **Actions, General**: workflow permissions **Read repository contents**, and turn on **Allow GitHub Actions to create and approve pull requests**. Release Please needs that.
- **General, Pull Requests**: only squash merging, with **Pull request title** as the message.
- **Rules**: `main` needs a pull request with the checks **Rust** and **Screens**. Do not ask for **Title**: it does not run on the pull request for a release. Tags that start with `v` can only be made by you and GitHub Actions, and never moved.
- **Advanced Security**: private vulnerability reporting, which `SECURITY.md` sends people to, and Dependabot alerts.
- The repository has to be **public**. The app has no password for a private one.
