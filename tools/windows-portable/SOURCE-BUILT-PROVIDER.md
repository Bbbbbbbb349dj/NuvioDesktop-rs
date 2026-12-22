# Explicit source-built Windows core runtime provider

This assembly path is for a **reviewed Windows x64 software-rendering development runtime**, not GPU/HDR playback, complete sidecar parity, or a full app release. The provider does not build, download, install, execute or distribute a runtime; the separate existing native gate still runs the exact extracted ZIP. No review document here is a grant of rights or permission to schedule a run. Native execution, complete corresponding-source and notice obligations remain independent outstanding gates.

Use only an explicitly authorized `workflow_dispatch` at the exact reviewed main commit in the dedicated repository, not a workflow triggered by a push. Supply the existing common-review inputs and mutually exclusive `--source-built-root <absolute private runner root>`, `--provider-review <root>/provider-review.json`, `--provider-review-sha256 <hash>`, `--scope core-only`. The existing canonical stored-synthetic fixture option works here (as does the more comprehensive Windows encoding path); neither can bypass the three real Windows launches. No command archives a checkout or searches arbitrary source trees.

## Exact staged inputs

Provider root is a separate private sibling of the source directory/output/build checkout. It contains **only**:

- `runtime/`: flat directory of source-built DLLs. Include the required exact `libmpv-2.dll` and every non-inbox import/dynamic root. Do not copy OS DLLs or compiler-support binaries from a developer install. A needed `libwinpthread-1.dll` must be built from its corresponding reviewed source (component `winpthreads` or `mingw-w64`), not justified by a toolchain install. Every PE is independently checked as x64 DLL; normal and delay imports use the pinned actual package validator.
- `runtime-build.json`: exact manifest described below.
- `runtime-privacy.json`: exact builder-side zero-hit privacy receipt, described below. Independently reviewed and hash-bound in the provider review.
- `provider-review.json`: independent human review, pin to exact manifest, runtime privacy receipt and app commit/hash.

All source/archive/recipe/notice files and private evidence receipts are explicitly named flat-file inputs under the separately authorized `--source-dir`. They may not alias each other or the existing common project-source/archive/runtime notice files. Source artifacts must be reviewed for actual content, original source authentication, completeness, correspondence to binaries, and redistribution. SHA matching alone cannot establish those facts. The parser will reject root entries outside the exact four-name set and unreferenced DLLs, but never scan or automatically include unlisted source files.

### Manifest schema (no additional fields)

`runtime-build.json`:

- `schema`: 1; `provider`: "source-built"; `target`: "x86_64-w64-mingw32ucrt".
- `build_flags`: booleans, all true, named `lgpl_or_compatible_only`, `software_render_api`, `native_wasapi`, `schannel`, `h264_aac`, `no_unreviewed_external_features`. These are reviewed source-build results; not automatic assertions by the packager.
- `toolchain`: target, compiler (canonical identifier), version, `source_receipt`, `config_receipt`. The last two are file references: `{"file":"exact-basename","bytes":123,"sha256":"64 lowercase hex characters"}`. Source receipt is authenticated compiler/source evidence, config receipt is parsed as described below. Compiler receipts remain private evidence.
- `components`: each component has `id, version, source_origin, source_sha256, build_recipe_sha256, files`. Source origin is reviewed immutable HTTPS without signed-token query or credentials. Must include canonical `mpv`, `ffmpeg` and every other DLL owner or static linked component. `files` entries are `{"role": "...", "input": FILE_REFERENCE}`: exactly one source and one recipe, at least one license; permitted supplemental roles `patch`, `generated-source`, `build-script`, `dependency-manifest`. Source/recipe hashes agree with the corresponding exact file references. Review entire authentic corresponding-source closure including generated and linked components; do not treat this schema as legal proof.
- `dlls`: exact rows `name, bytes, sha256, component, version, source_sha256, build_recipe_sha256, linked_components, imports`. Names are canonical lower-case DLL basenames, version/source/recipe match the owning component, linked_components is an explicit list of additional known component IDs (for statically linked code). Imports is a sorted unique list of lower-case names from both normal and delay PE tables. All non-inbox imports and runtime-loaded DLLs must resolve to the exact adjacent set; no ambient fallback. `libmpv-2.dll` belongs to `mpv`.
- `dynamic_roots`: exact reviewed additional DLL root names within inventory; do not use this to include unused files. Dynamic/runtime loads must be independently reviewed; static tables alone cannot prove their completeness.

The `config_receipt` must be an actual source-build receipt (not generated from arbitrary runtime files after the fact). Its fields are `schema` (1), `target, compiler, version, compiler_sha256, build_flags, components`. The toolchain/flags match the manifest. Each receipt component has `id, version, source_sha256, build_recipe_sha256, configure_argv, build_argv, output_sha256`. Both argvs are nonempty bounded lists of strings, documenting exact configuration and build invocations. `output_sha256` maps each actually emitted owned runtime DLL's name to hash; static-only linked components have an empty map. Receipt must have the same complete component set. The packager verifies these pins/results and independent reviewer evidence, but does not independently execute the build. Do not include machine secrets or unrelated data in these receipts.

### Required source-built runtime privacy admission

After the actual source-built runtime is staged and the exact `runtime-build.json`
is final, the authorized builder must generate a new count-only receipt. Supply
every known actual physical private build/source/output/scratch and scoped temp
root as a JSON list in the named process environment
`NUVIO_PRIVATE_ROOTS_JSON`. Set it through a non-logging subprocess environment;
never put the actual root values in a shared command, manifest, receipt or log.
For a canonical absolute manifest and adjacent flat runtime directory:

```bash
python tools/windows-portable/source_built_privacy.py emit "$manifest" "$manifest_sha256" "$runtime"
```

This checks exact nominated canonical DLL basenames, SHA-256, byte sizes and full
set equality, and scans their validated x64 PE bytes for the supplied root
markers in UTF-8/ASCII and UTF-16LE with region counts (including debug,
.rdata and outside sections). It refuses a missing or incomplete runtime,
changed bytes, invalid roots/PE, count limits or **any** hit. It writes the
fresh exclusive `runtime-privacy.json` only after all nominated DLLs pass.
No root values, physical paths or matched strings are serialized.

The receipt contains a fixed scope/schema, exact final manifest SHA, reviewed
emitter/verifier and scanner source code SHA, count of provided roots (not
their values), and each exact nominated DLL's name, size/hash, file-backed
section count and all-zero numeric hit counts. The provider re-verifies the
actual reviewed receipt hash, manifest binding, tool identities and exact
coverage before package assembly, and rechecks them after replay. A stale
receipt, nonzero count, unknown field, omitted DLL or changed file is refused
even if a different receipt hash is supplied. The independent reviewer must
actually examine the builder evidence, the sufficiency of the privately
selected roots and this exact receipt; a metadata receipt alone cannot
prove its generator ran or all private paths/rights were covered. No automatic
approval or general privacy/rights certification. The receipt is private
review material, not copied into the runtime or source ZIP; the public provider
manifest records only receipt/tool hashes and fixed scope.

For read-only standalone verification before any Windows execution:

```bash
python tools/windows-portable/source_built_privacy.py verify "$manifest" "$manifest_sha256" "$runtime" "$reviewed_privacy_receipt_sha256"
```

Passing marker counts are necessary but not sufficient; the independent
review and native extracted-package/runtime gates remain required.

`provider-review.json` fields: `provider` = "source-built", `manifest_sha256, privacy_receipt_sha256, project_commit, app_sha256, review, private_evidence`. The task's actual independent review must expressly name reviewer and scope `private-development-recipients`; `non_dll_runtime_required=false`. Required positive review fields: `approved, complete_corresponding_source_reviewed, exact_binary_build_reviewed, redistribution_terms_reviewed, notices_complete_reviewed, runtime_dynamic_roots_complete_reviewed, source_origins_and_authentication_reviewed, security_applicability_reviewed, software_only_scope_reviewed, libmpv_abi_2_reviewed, runtime_privacy_receipt_reviewed`. Private evidence consists of exactly one role/file-reference entry per `source-build-provenance, linked-component-inventory, toolchain-and-flags, source-correspondence-review, security-review, rights-review, runtime-dynamic-and-abi-review`. These file bytes and both compiler receipts are verified and rechecked, never included in the companion ZIP or printed.

The existing common independent review also pins provider name, provider review SHA and `source_built_provider_sha256`, exact observed inventory (app hash, sorted DLL rows, dynamic roots), project source and notices, actual native probe/codec/inspector pins. Do not mix with MSYS2 or first-party static release review fields. Exact app and source-companion ZIPs are still created privately, replayed and shared three-launch test executed. All provider, source, receipts and outputs are rechecked after replay. No final output on failure. Engine-complete remains deliberately blocked at the existing sidecar gate.

## Local verification and limitations

Run `python -B -m unittest -v test_source_built_provider test_source_built_privacy test_check_pe_privacy` from the ordinary tools directory (or standard test discovery). The tests synthesize inert PE normal and delay tables and parse them with the existing independent bounded parser; the actual production path delegates to the exact project package validator. Normal and delay imports, real canonical synthetic AVI and MP4, exact actual ZIP replay and synthetic rejection cases are checked. Additional source-only tests generate actual count-only receipts on inert PE fixture data, reject changed, repinned-invalid, missing-coverage, wrong-tool/nonzero-count and post-replay receipt cases. Actual sourcing, linked Windows runtime, Windows process/module/playback observations and independent redistribution approval are not tested here. Neither this document nor test fixture grants permission to claim any such result.
