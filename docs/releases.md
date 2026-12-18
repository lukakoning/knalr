# Publishing a CLI release

Use the GitHub CLI signed in to `lukakoning/knalr` and Python 3.9 or newer.
Release the same executables that passed CI.

1. Update the version in Cargo.toml and Cargo.lock. Push to main and wait
   for all jobs to pass, including the R semantics checks. Copy the run ID from the Actions URL.
2. Run `python .github/prepare-release.py RUN_ID 0.6.0`, substituting the
   actual version. The script accepts only a successful push to main. It
   checks GitHub's archive digests and each executable's SHA-256 checksum
   before writing a fresh directory under `target/`.
3. Add the changes to the notes file printed by the script. Keep the
   experimental notice on all releases before 1.0.0.
   Check that the printed commit is the one you intend to release and the
   tag is unused. Draft the release with that full commit SHA. For example,
   in a shell that expands wildcards, run

   ```sh
   gh release create v0.6.0 target/knalr-0.6.0/* --draft --target COMMIT_SHA \
     --title "knalr 0.6.0" --notes-file target/release-notes-v0.6.0.md
   ```

4. Verify the draft points to the right commit and contains three binaries
   and `SHA256SUMS`. Publish it with `gh release edit v0.6.0 --draft=false`.
   Download the assets again and check them against the local hashes.
   Never replace published binaries in place. Use a new version for fixes.
5. After verifying the published assets, run
   `python .github/sync-release.py --update X.Y.Z` from the root to update
   the manifest, standalone installers, uv, Action and upgrade tests.
   Run `python .github/sync-release.py` to verify consistency. Review the
   diff and confirm the new installer and Action commit passes CI.
6. Tag that tested commit separately as `action-vX.Y.Z`. Never move an
   existing tag. CLI tags precede the updated hashes and may use an older
   CLI when used as Actions or uv sources. Pin the Action in `examples/knalr.yaml` to the tested commit. Keep the
   R and shell installer URLs on `main`. Check the version in the download
   and Cargo instructions. The installer and Action updates follow the CLI
   tag because they include hashes of the published binaries.
