# Prepare source-built review drafts in one command

`draft_source_built.py` projects explicitly selected, actual component build receipts into deterministic runtime/configuration/common-review manifests. It does **not** make a package, build or execute anything, read any runtime binary, archive a checkout, download data, authorize access or certify redistribution. It has no automatic approval path. All approval booleans are false, scope is deliberately invalid for release, and output filenames carry `.draft`. An independent human reviewer must actually review the source-build correspondence, rights, complete notices and dependencies before a real provider run.

## Quick start (from the ordinary authorized project checkout)

1. Choose one dedicated local source/evidence directory containing only inputs you are authorized to use. Supply the actual source archives, build recipes, each component's license files, compiler authentication receipt, actual normalized component build receipts, actual project corresponding-source archive, project license file and reviewed runtime notices file. Do not have this helper obtain or recreate a private checkout/archive. If a necessary input is not approved, leave it out and stop final distribution.
2. Make a **selection plan** (example below), naming only individual flat filenames in that source directory. Use a digest pin for authenticated upstream inputs and receipts whenever available (`{"file":"NAME","bytes":123,"sha256":"..."}`). A plain `{"file":"NAME"}` is suitable for an owner-supplied source archive whose hash you want to calculate: the pinned selection plan, explicit directory and actual owner authorization identify precisely that selected file. Input filenames are not discovered by glob or directory recursion; symlinks/reparse points, hardlinks, binaries, duplicate/aliased source and evidence roles and traversal are refused.
3. Compute the selection plan hash and run once. Output directory must be fresh, separate from the source directory, with basename `source-built-drafts`. On PowerShell:

   ```powershell
   $plan=(Resolve-Path .\source-built-selection.json).Path
   $source=(Resolve-Path .\reviewed-source-inputs).Path
   $hash=(Get-FileHash -LiteralPath $plan -Algorithm SHA256).Hash.ToLowerInvariant()
   $output=Join-Path (Get-Location).Path 'source-built-drafts'
   python tools/windows-portable/draft_source_built.py draft --plan $plan --plan-sha256 $hash --source-dir $source --output $output
   ```

   On Bash with absolute paths and an existing parent directory:

   ```bash
   python3 -B tools/windows-portable/draft_source_built.py draft --plan "$plan" \
      --plan-sha256 "$(sha256sum "$plan" | cut -d' ' -f1)" \
      --source-dir "$source" --output "$output"
   ```

It creates five fresh files: the draft runtime manifest, paired aggregate configuration receipt, provider review, common review and `DRAFT-INDEX.json`. The latter records exact per-component build receipt identities, structured component notice index, project license/validator pins, deterministic draft hashes and **structural gaps**. Even an empty structural gap list does not establish approval or runtime completeness. The helper doesn't infer feature support from compiler flags or DLL names. Runtime privacy remains an explicit pending structural gap because the draft helper never reads or scans runtime DLLs. Its provider review leaves `privacy_receipt_sha256` null and `runtime_privacy_receipt_reviewed` false.

## Input selection plan

This short *illustrative* plan demonstrates one component. Extend `components` for every actually built DLL owner and statically linked component, including mpv, ffmpeg and the genuine compiler-runtime source if required by imports. Dynamic roots must come from actual reviewed build/runtime-load evidence. Replace all placeholder digests, commit and filenames; deliberately omit a missing private review document instead of fabricating one. A component with no actual build receipt cannot be silently promoted by the helper. Flags below start false until the build team supplies observed evidence.

```json
{
  "schema": 1,
  "target": "x86_64-w64-mingw32ucrt",
  "features": {
    "lgpl_or_compatible_only": false,
    "software_render_api": false,
    "native_wasapi": false,
    "schannel": false,
    "h264_aac": false,
    "no_unreviewed_external_features": false
  },
  "toolchain": {
    "compiler": "gcc-ucrt",
    "version": "14.2.0",
    "compiler_sha256": "<actual compiler SHA-256>",
    "source_receipt": {"file": "authenticated-toolchain-receipt.json"}
  },
  "components": [
    {
      "id": "ffmpeg",
      "version": "8.1.4",
      "source_origin": "https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz",
      "files": [
        {"role": "source", "input": {"file": "ffmpeg-8.1.4.tar.xz"}},
        {"role": "recipe", "input": {"file": "ffmpeg-build-recipe.sh"}},
        {"role": "license", "input": {"file": "ffmpeg-COPYING.LGPLv2.1"}}
      ],
      "build_receipt": {"file": "ffmpeg-actual-build-receipt.json"}
    }
  ],
  "dynamic_roots": [],
  "project": {
    "git_commit": "<exact full source commit>",
    "app_sha256": "<actual executable SHA-256 from authorized builder>",
    "source": {"file": "exact-reviewed-project-source.tar.gz"},
    "license": {"file": "project-LICENSE.txt"},
    "notices": {"file": "RuntimeNotices.txt"},
    "console_inspector_sha256": "<actual inspector SHA-256>",
    "package_script_sha256": "<exact reviewed package-native validator SHA-256>"
  },
  "private_evidence": []
}
```

`private_evidence` entries are `{"role":"rights-review","input":{"file":"independent-rights-review.txt"}}` and so on, for the seven exact roles defined in [SOURCE-BUILT-PROVIDER.md](SOURCE-BUILT-PROVIDER.md). Compiler/source/component receipts are metadata from actual, authenticated builds, not claims by the draft helper. Complete source correspondence includes supplemental files, patches, generated sources/build scripts and notices; add the applicable source roles defined in the provider contract.

### Build receipt emitted by each actual component build

Use the following neutral schema for the build producer to record real steps at configure/link time. It keeps the selection plan concise: DLL rows, source/recipe hashes and actual argv come from independently reviewed **real build receipts**, not manually repeated in separate manifests. Both normal and delay imports must actually have been measured by a suitable build-side inspection, normalized lower-case/sorted/unique. The actual Windows package validator will remeasure them later. Static-only components emit a zero-length `dlls` list and must be associated with actual `linked_components` on an owning DLL.

```json
{
  "schema": 1,
  "target": "x86_64-w64-mingw32ucrt",
  "id": "ffmpeg",
  "version": "8.1.4",
  "source_sha256": "<actual source archive SHA-256>",
  "build_recipe_sha256": "<actual recipe SHA-256>",
  "compiler_sha256": "<actual compiler SHA-256>",
  "configure_argv": ["<actual configure invocation and arguments>"],
  "build_argv": ["<actual build invocation and arguments>"],
  "dlls": [
    {
      "name": "avcodec-62.dll",
      "bytes": 2874880,
      "sha256": "<actual output SHA-256>",
      "imports": ["<actual sorted unique normal and delay imports>"],
      "linked_components": []
    }
  ]
}
```

The build team can also provide one aggregate receipt shaped as `{"compiler_version":"actual compiler version text","target":"x86_64-w64-mingw32ucrt","scope":"actual receipt scope","records":[...]}`, where each record has the neutral component schema above. The plan can point each component's `build_receipt` at the same exact aggregate by using `{"file":"actual-component-receipts.json","sha256":"<exact digest>","record":"ffmpeg"}` and the corresponding record ID for each other component. No splitting, file copying, duplicate source or evidence aliases are needed. The draft index reports aggregate members not selected by the plan. This is especially useful for the actual preliminary FFmpeg, winpthreads and libplacebo producer receipts, which are still incomplete with respect to the whole runtime. Always retain and review the original aggregate bytes.

The existing independent cross-link lane's `ucrt-dll-receipt.json` is deliberately a narrower format. Read its exact **metadata only** using:

```bash
python3 -B tools/windows-portable/draft_source_built.py inspect-link-receipt \
  --receipt "$absolute_receipt" --sha256 "$receipt_sha256"
```

This reports recorded import names and DLL size/hashes, not actual PE import closure, complete configure evidence or native playback. Do not turn a partial link receipt into a fake full receipt by inventing missing argv, delay imports, linked source components or compiler identity. The real source-built lane must retain those facts and review exact sources.

## Handoff for independent release review

Review the draft index and actual referenced evidence independently. Retain the original per-component receipts; the aggregate configuration receipt is a deterministic projection of their observed steps. Keep the aggregate exact config bytes in the authorized source root at its declared basename, and include the reviewed per-component receipts in actual source-build provenance evidence. If actual source/notice/rights evidence changes, regenerate drafts from an updated explicitly authorized selection plan; never edit a hash around changed source bytes. The separately supplied project notices file is not legally validated or regenerated by this helper; the index enumerates exact component license inputs for review.

After the runtime-build manifest is final, the authorized source-built builder must stage and scan that exact runtime using `source_built_privacy.py emit` as described in the provider contract. The draft helper does not emit a privacy receipt, choose private roots, fill its hash, or mark its review positive. The independently reviewed provider review must bind the actual final `runtime-privacy.json` hash and the exact manifest SHA. Only after independent positive review, place the reviewed runtime manifest, builder privacy receipt and provider review at the canonical provider-root names in the provider contract. The provider review and common review require their own exact independent approvals; the common review must bind the SHA-256 of the **final reviewed provider review**, not the draft. The packager must then verify the exact reviewed inputs, native extracted-ZIP process/module/video probes and post-probe identities. This command never schedules Actions, marks either review approved, creates release artifacts, or transfers files.
