# PolyAct npm release

Before building or testing from source, run `python prepare_source.py` once at the repository root with Python 3.11+. See [source preparation](../UPSTREAM.md#source-preparation).

## Six-platform releases

Follow the [CI release procedure](../.github/ci/README.md#publishing-a-new-version).
Use the seven npm archives from one accepted commit. Keep the input
`package.json` private. The CI staging script generates publishable
manifests for the launcher and six platform packages.

Validate the seven tarballs and their individual checksum files together
in `ci-out/`. Compare the resulting SHA256SUMS against the independent
candidate-checksums artifact.

```sh
python .github/ci/stage.py verify
```

Use a maintainer account with publish access to the polyact organization.
Publish the six platform packages with public access first. Verify the
registry integrity of each before publishing the launcher that depends on
them. Use the latest tag for stable releases. Never reuse a published
version. Keep all registry credentials outside the checkout and CI artifacts.

The older `build_registry.py` and `publish_registry.py` command lines only
handle the two x64 targets from 0.177.5. Their helper functions still support
the current CI pipeline.
