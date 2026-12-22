## Exploration: local-prisma-revamp

Repo: D:\Proyectos\dictum-local-publicacion (git). Prototype: D:\Proyectos\dictum-ui-prototipo (Prisma). Prior art: D:\Proyectos\transcriptor-prueba\source (non-git, drifted).

### Current State

**Pipeline (src-tauri/src/commands.rs, 1888 lines, god module).** `start()` -> audio + optional realtime session; `stop_pipeline()` -> `process_capture()` (lines 645-1075) has THREE exits:
1. `paste_polished` (local only): raw -> `live_cleanup::clean` (Ollama, loopback 127.0.0.1:11434) -> `format::polish_live_cleanup` validator -> inject / draft replace.
2. Live typed: realtime already typed partials append-only; at end `inject::live_update(live, raw)`; optional async `spawn_live_cleanup` preview.
3. Batch non-polished: snippets -> (cloud LLM `format::format_text` | command mode) -> inject.
All three call `store.history_details` via `keep_inserted` when history enabled.

**Vocabulary today.** Table `dictionary(id, term UNIQUE NOCASE, created_at, source)`; `DictionaryTerm` has no variants/enabled/note. Flow: `process_capture` and `run_realtime` flatten to `Vec<String>` of terms, then:
- `TranscribeOpts.biasing` -> ONLY used by Whisper `set_initial_prompt(terms.join(", "))` (native.rs:632) and cloud vendors. **Parakeet, Qwen, Moonshine and Nemotron ignore it completely** (native.rs only reads biasing in the whisper branch). The user's ASR (Parakeet v3) has zero vocabulary influence today.
- `format::live_cleanup_messages`: first 32 terms go in the Ollama system prompt as "Vocabulario de referencia".
- `format::check_unit` rejects a model output that drops a dictionary term present in raw (`Reject::Protected`); `capitalize_sentence` / `raw_units` use terms so sentence-start capitalization and implicit splits don't break names.
- `learn_correction` (commands.rs:1441, `correction_terms` diff at 1664-1888) lives for History's "correct this" UX; frontend only call is bridge.ts:90.

**Settings.** `AppSettings` (store.rs:84) is `#[serde(default)]` and stored as JSON in `settings` table + mirrored to config.json. Unknown keys are ignored on read, so dropping fields needs no code for parsing; the only hazards are *values* that become invalid (provider != "offline", realtime.provider != "offline", model ids of cloud providers).

**Realtime/local Live.** `transcribe/realtime.rs` = cloud WebSocket (Mistral/OpenAI-compatible) + shared types `RealtimeSession`, `RealtimeEvent`, `RealtimeDialect`. The local path is `live_vendors::native()` (live_vendors.rs:473-566, drives sherpa OnlineRecognizer + prosody). So realtime.rs/live_vendors.rs are NOT wholly dead: keep the types and `native()` (~150 lines), delete the dialect/websocket code. `run_realtime` in commands.rs (1151-1330) has cloud reconnect logic (`incremental`, MAX_ATTEMPTS, key/endpoint) that collapses to a single native session.

**Frontend.** src/ is ~100 KB across dense one-line-heavy files: App.tsx (page state, no router), routes/{Home,History,Dictionary,Snippets,Settings(29 KB),Onboarding(13 KB),Overlay}.tsx, components/*, lib/{bridge,types,i18n,defaults,providers,hotkey}.ts, single styles.css (290 lines). i18n = `t(en, fr)` inline pairs everywhere (every user-facing string is touched by the FR->ES change). Tests: Home/Onboarding/Overlay (.test.tsx), defaults/hotkey/providers (.test.ts) ~ 26 cases. CSP `connect-src 'self' ipc:` already blocks webview network; all HTTP is Rust-side.

**Prototype Prisma** (index/styles/data/app.js, 1218 lines; NOTAS.md read). Screens: Inicio, Vocabulario, Modelos locales, Ajustes, Configuracion inicial, Capsula flotante. Vocabulary data model in prototype: `{term, variants[], note, enabled}`; replacement = longest variant first, single pass, word boundaries, normalized (case/space/Unicode); validation: empty term, duplicate term, variant colliding with other term/variant. NOTAS.md already specifies the schema migration (keep id/term/created_at/source; add enabled, note; related variants table with normalized UNIQUE key; cascade delete).

### Vocabulary: approaches compared

| Approach | What it does | Pros | Cons | Effort |
|---|---|---|---|---|
| (a) Deterministic post-ASR replacement | normalized, longest-first, word-boundary pass over final text | Predictable, instant (<1 ms), works for ALL engines, testable, powers the "probar" box with the exact same code | Only fixes variants the user declared; no contextual disambiguation (e.g. "cloud" in "cloud storage" always becomes Claude) | Low-Med |
| (b) Variants in Ollama prompt (prior art SoundAlias) | prompt says "«cloud» -> «Claude» only if context says so", validator accepts declared alias edits | Context-aware (disambiguates cloud/Claude); already battle-tested with tests (alias tests at prior-art format.rs:1856-1976) | Needs Ollama running; 4B model non-deterministic; only applies when polish is on; prior-art stores aliases as the string "heard => term" in the `dictionary.term` column (hack, collides with the validated schema), threaded through a ~100-line diff to format.rs (2330 lines vs 1885 here) | Med |
| (c) sherpa-onnx hotwords | bias decoder toward canonical terms | Fixes at source, helps even with polish off, handles unknown acoustic variants | See evidence below: needs modified_beam_search, BPE vocab not shipped, latency unmeasured, benefit uncertain | High + spike |

**Prior art evaluation (transcriptor-prueba).** `SoundAlias` / `CleanupDictionary::parse` / `is_plain_dictionary_entry` is approach (b) only. It has NO deterministic replacement and NO schema: aliases are encoded as `"heard=>term"` strings in the same list. Reusable pieces: the `valid_side` validation (<=80 bytes, alnum ends, no `<>=`/control chars), `matches_heard` (case-insensitive word-sequence match), the multiword alias acceptance in `check_unit` and its tests. Not reusable as-is: the string encoding and the `is_plain_dictionary_entry` filter (exists only to keep `=>` entries out of cloud providers; moot once cloud is gone). Port the *concepts* against a typed `VocabEntry { term, variants[], enabled }`, don't copy the file (non-git, drifted; check_unit changes must be re-derived against current format.rs).

**sherpa-onnx hotwords evidence** (sherpa-onnx master source, crate pinned =1.13.8; local registry/source not present so verified upstream, NOT against 1.13.8 tag):
- `offline-recognizer-transducer-nemo-impl.h` creates `OfflineTransducerGreedySearchNeMoDecoder` or `OfflineTransducerModifiedBeamSearchNeMoDecoder` by `decoding_method`; `InitHotwords()` runs only in the modified_beam_search branch when `hotwords_file` is set. Online NeMo impl same (`OnlineTransducerModifiedBeamSearchNeMoDecoder`, plus per-stream `CreateStream(hotwords)`). `offline-transducer-modified-beam-search-nemo-decoder.cc` handles TDT durations and ContextGraph scoring. => Parakeet TDT v3 (offline) and Nemotron streaming (online) are architecturally supported.
- Rust: safe crate `OfflineRecognizerConfig` exposes `decoding_method`, `max_active_paths`, `hotwords_file`, `hotwords_score` (docs.rs 1.13.8). Vendored sys has per-stream `hotwords` args (offline_asr.rs:239, online_asr.rs:143) and `modeling_unit`/`bpe_vocab` fields.
- Blockers/unknowns: (1) hotword text must be tokenized: `EncodeHotwords(modeling_unit, symbol_table, bpe_encoder)`; the BPE encoder is only built when `bpe_vocab` is set. Our catalog ships only `tokens.txt` for Parakeet/Nemotron (no sentencepiece vocab) -> must verify whether tokens.txt suffices (`modeling_unit` "bpe" + vocab) or extra files must be added to catalog + sha256 pins; (2) `hotwords_file` is static at recognizer creation -> changing vocabulary means recreating a ~480 MB model (seconds) unless per-stream hotwords work from the Rust wrapper (sys supports; wrapper unverified); (3) latency of modified_beam_search vs greedy on CPU is NOT measured anywhere in repo; do not promise a number; (4) hotwords only boost toward *canonical* spellings; they do not know "cloud" is a variant, so benefit for homophones like cloud/Claude is plausible but unproven; (5) `scripts/eval/asr` exists (run_eval.py, phrases.json) -> reuse for a measured A/B.

**Recommendation (layered):**
- L1 (ship in this change): deterministic replacement (a) in a pure Rust module `vocabulary` (no tauri deps) with ONE `apply(text, &[Entry]) -> (String, Vec<Applied>)` used by dictation pipeline AND the "probar" command. Applied to the final raw text BEFORE Ollama polish and before insertion; keep raw unmodified for the raw/result comparison on Home. Entries' canonical terms keep flowing to the Ollama prompt vocabulary + Protected check (so polish can't revert "Claude" to "cloud"), and Whisper initial_prompt (canonical only).
- L2 (same change, small): feed declared variants as "equivalencias" in the Ollama prompt (port prior-art concept) ONLY if L1 shows over-replacement complaints; start simpler: L1 is idempotent so polish sees already-corrected text. Mark optional.
- L3 (separate spike, NOT in this change): hotwords for Parakeet/Nemotron behind a flag after measuring with scripts/eval/asr (WER on vocabulary phrases + RTF).
- Live typing: partials must stay append-only (`append_realtime_text` requires strict prefix extension), so apply replacement only on the final text; `live_update(live, final)` already rewrites the typed draft (cost: backspace-retype of changed words). Showing corrected text in the HUD partial preview is safe (display only). Per-Committed-segment application is a later optimization (risky with the prefix rule).

**Schema migration (rusqlite 0.42, `Store::migrate` is idempotent CREATE IF NOT EXISTS + PRAGMA table_info ALTER pattern).** No `user_version` yet. Proposal:
1. `PRAGMA user_version` gate (0 -> 1) inside one transaction: `ALTER TABLE dictionary ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1; ADD COLUMN note TEXT NOT NULL DEFAULT ''`; `CREATE TABLE vocabulary_variant(id PK, term_id REFERENCES dictionary(id) ON DELETE CASCADE, variant TEXT NOT NULL, norm TEXT NOT NULL UNIQUE)` (foreign_keys is already ON in `connection()`).
2. Normalization key (`norm`) computed in Rust at write time (lowercase + NFKC + collapse whitespace; accent folding is a product decision: Spanish "tauri/taurí" - recommend fold diacritics for matching only). Needs `unicode-normalization` crate (not currently a dependency; in Cargo.lock only as unicode-segmentation/ident) or accept NFC+lowercase manually.
3. Collision validation in Rust (term vs term, variant vs term, variant vs variant) inside one transaction command `save_vocab_entry(id?, term, variants[], note, enabled)`.
4. Existing rows: untouched ids/terms; source 'auto' rows (from learn_correction) stay as plain terms. Legacy sync payload `export_sync` goes away with sync.
5. Same-release cleanup in the same migration (version 2): `DROP TABLE history; DROP TABLE snippets; VACUUM` (privacy: decision says remove history) - destructive, flag in proposal; provide no undo. Delete `<config>/providers/*.json` + catalogue-cache.json.

### Removal blast radius

Rust (approx line counts, current):
| Area | Files | Action |
|---|---|---|
| Cloud STT | transcribe/generic.rs 372, vendors.rs 619, aws.rs 203, live_vendors.rs 717 (keep `native()` + prosody helpers ~200, move out), realtime.rs 507 (keep types ~60) | delete / shrink |
| Provider plumbing | store.rs `ProviderManifest`, providers(), save_provider, cache_catalogue, `builtin_providers`, `allows_batch_after_live`, validate_settings provider rules; catalog/providers.json; commands `save_provider`, `validate_api_key`(still used by LocalModels `use` to check offline model -> replace with `select_model`), `refresh_provider_catalog`, `save_api_key`; `transcribe::create_provider` -> direct `NativeProvider` | delete |
| Keychain | keychain.rs 26 + Cargo `keyring` | delete (optionally keep a one-release `purge_legacy_credentials()` to remove orphaned Windows Credential Manager entries) |
| Sync | sync.rs 186, `run_sync`, SyncPayload/export_sync/import_sync, Cargo aes-gcm, argon2, (rand if unused elsewhere) | delete |
| Command mode | hotkey.rs command shortcut registration (register(), check_available), `command_hotkey` setting, `AppState.command_mode`, process_capture branch (~90 lines), `format::FormatIntent/assistant_query`, `start(command_mode)` param, `last_inserted` (still needed? only for command mode and "keep_inserted" -> replace by `last_dictation`) | delete |
| History | store history fns + table, `get_history/delete_history`, HistorySettings, `purge_history` at startup (lib.rs:22), `keep_inserted` history write, cost fields | delete; replace with in-memory `last_dictation {raw, final, at}` |
| Snippets | store snippets, `format::expand_snippets`, `snippets_verbatim`, commands save/remove_snippet | delete |
| Cloud format | format.rs lines 1-160 (`format_text`, `build_system_prompt`, `infer_tone`, tone-by-app), `focus.rs` app context only used for tone (keep `focus::current()` for still_focused/insertion) | delete ~250 + tests |
| Settings fields | provider_models, provider_endpoints, local_endpoint, command_hotkey, formatting, snippets_verbatim, history, zero_retention, fallback_provider, allow_cloud_fallback, sync, realtime.provider | remove |
| CLI | src/bin/dictum-cli.rs 235 + tests/cli.rs: uses create_provider/keychain/provider flags | rewrite local-only or trim (decision for proposal) |
| Cargo deps now dead | tokio-tungstenite, hmac, crc32fast, aes-gcm, argon2, keyring, base64 (check native), `url` (store/commands uses), reqwest features `multipart`,`stream`(stream used by model download - keep), futures-util partially | prune |
| Docs | README(.en), PRIVACY, SECURITY, CONTRIBUTING, docs/provider-*.fr.md x3, docs/transcription-provider-research.fr.md, examples/providers/openai-compatible.json, docs/local-models.md, releases | rewrite / delete |

Keep: transcribe/native.rs (918), prosody.rs (812), audio.rs, inject.rs, autostart.rs, focus.rs, hotkey.rs (minus command), live_cleanup.rs (+ new `check_ollama`), format.rs live-cleanup core (~1300 lines incl. tests).

**Settings migration (read path, in `Store::settings()`/`normalize`):** bump `settingsSchema: u32`. For schema < 2: force `provider = "offline"`; if `model` not in local catalogue -> `parakeet-v3` if installed else `whisper-base` (catalogue default); `realtime.provider = "offline"`, `realtime.model` -> `nemotron-streaming` if invalid; map `liveCleanup.pasteAtEnd`/`enabled` into the single "pulido" toggle (prototype: enabled+pasteAtEnd move together; keep `inlineDraft` untouched); keep `hotkey` (hold+realtime already normalized to toggle); `uiLanguage` "fr" -> "auto" (resolves to ES/EN); keep `onboardingComplete` as-is (existing users must NOT see onboarding again) but if the saved model is no longer valid, show a dismissible banner on Modelos instead of re-running onboarding; `setupVerified` unchanged. Persist back on first read. Unknown keys silently dropped by serde (no code). Also `settings()` currently falls back to defaults on parse failure (`unwrap_or_default`) - a bad migration would silently reset onboarding; add a test with a real legacy config.json fixture (cloud-configured user).

### Frontend restructure (Prisma)

Proposed feature-folder (screaming) layout, container/presentational inside each feature:
```
src/
  app/            App.tsx (shell + nav state), Sidebar, ThemeProvider, loader/error
  shared/         ui/ (Button, Card, Field, Dialog, Toast), i18n/ (catalog ES/EN), lib/bridge split by feature
  features/
    dictation/    HomeScreen (container) + RecordPanel, EnginesStrip, LastDictation (presentational), AddFromLast dialog, Overlay/
    vocabulary/   VocabularyScreen, EntryTable, EntryDialog, TryBox, model/{types,normalize,tryReplace.ts?}, api.ts
    models/       ModelsScreen, ModelCard, OllamaStatus, api.ts
    settings/     SettingsScreen, MicTest, ShortcutBehavior, ...
    onboarding/   Wizard steps
```
- The prototype's replacement logic must NOT be reimplemented in TS for production; "probar" calls Rust `test_vocabulary(text)` (same engine as dictation). TS keeps only form validation messaging; Rust is the validator (NOTAS.md says so).
- Bridge: split `lib/bridge.ts` (139 lines) into per-feature `api.ts` that share a tiny `invoke` wrapper + `isTauri()` browser fallback (keeps `npm test`/vite preview working).
- i18n: replace `t(en, fr)` with a typed keyed catalog `{ key: [es, en] }` (the prototype's `copy` is already this shape) - tests can assert no missing keys; locale resolution auto -> navigator es/en, default ES. Do this in slice 0 so all new screens use it.
- Styling: port Prisma CSS (356 lines in prototype) as CSS variables + tokens (`data-theme` light/dark) replacing styles.css (290); keep plain CSS (no new deps). Overlay window gets its own small stylesheet.
- Existing tests: Home/Onboarding/Overlay tests are rewritten per feature; providers.test.ts, defaults.test.ts (browserBootstrap) partially; hotkey.test.ts kept.
- Backend additions the screens need: `list_vocabulary`, `save_vocab_entry`, `delete_vocab_entry`, `toggle_vocab_entry`, `test_vocabulary`, `get_last_dictation` + event (raw/final/polished flag), `check_ollama` (exposes live_cleanup checked_model: service up / local-only / model present), `select_model` (replace validate_api_key("offline")), settings keys for uiLanguage `es|en|auto`.

**commands.rs split: recommendation = DEFER the mechanical split to a follow-up refactor change, but do two things now.** (1) The removals shrink it from 1888 to about 1100 (`run_realtime`, command mode, fallback, history, sync, cloud validate gone). (2) New code does not go in commands.rs: new `vocabulary` domain module (pure), `commands/vocabulary.rs` is not needed yet - put thin tauri commands in a new `commands_vocabulary.rs`/`vocab_commands.rs` or convert `commands.rs` -> `commands/mod.rs` with `vocabulary.rs` as first child. Reason: moving 1100 lines of the pipeline alongside behavior change makes the diff unreviewable (400-line budget) and risks the delicate live/draft/modifier-release logic; the three `process_capture` exits become two after removal and are then a much cheaper split (`pipeline.rs`, `live.rs`, `overlay.rs`, `models.rs`, `settings.rs`).

### Rough size estimates (changed lines = added+deleted)

| Slice | Content | ~Lines | Notes |
|---|---|---|---|
| S1 Vocabulary backend | migration v1, store CRUD + collision validation, `vocabulary::apply` + tests, commands (list/save/delete/test), pipeline wiring (raw->apply->polish; canonical terms to Ollama/Whisper), `last_dictation` | +650 / -60 | splittable S1a store+matcher (~400), S1b wiring+commands (~300). Strict TDD: Rust tests via build-repo.ps1 -TestRust |
| S2 Remove cloud STT + providers + keychain | transcribe/*, provider store, catalog, commands, deps, CLI | -3200 / +150 | pure deletion; needs `size:exception` or split transcribe (-2500) vs plumbing (-900) |
| S3 Remove sync/history/snippets/command mode/cloud format/settings fields + migration | store, commands, hotkey, format.rs head, lib.rs, settings migration + fixture tests | -1700 / +300 | migration code is the review-worthy part (~250) |
| S4 Frontend foundation | i18n catalog ES/EN, shared ui, Prisma tokens/CSS, shell/Sidebar, bridge split | +800 / -300 | |
| S5 Inicio + Overlay | Home, last dictation, add-from-last, overlay | +450 / -350 | needs backend last_dictation + polished flag |
| S6 Vocabulario | screen, dialog, try box, validation errors | +500 / -80 | depends on S1 |
| S7 Modelos + Ollama | models screen, `check_ollama`, `select_model` | +400 / -250 | |
| S8 Ajustes + Onboarding | settings rewrite (29 KB -> ~10 KB), wizard | +600 / -900 | |
| S9 Docs/README/PRIVACY/CI | rewrite, delete provider docs | +200 / -1500 | docs mostly deletions |
| Total | | ~ +4000 / -8300 | |
Suggested chain order: S1 -> S2 -> S3 (backend, UI temporarily broken or gated) ... Better: S4 first is independent; S1/S6 vertical; keep app shippable by landing frontend screens that no longer call removed commands BEFORE deleting the commands (S5/S7/S8 before S2/S3), or do one chained branch and release only at the end. Decide in proposal.

### Risks
- Hotwords unverified vs pinned 1.13.8 and BPE vocab not in catalog; keep out of scope; spike with measured WER/RTF.
- Deterministic replacement false positives ("cloud storage" -> "Claude"); mitigation: per-entry enabled flag, applied-corrections list shown on Home, longest-match, optional "solo si..." later.
- Live typing prefix rule: replacement mid-stream would break `append_realtime_text`; final-only application causes visible retype.
- Destructive migration (drop history/snippets, delete provider json, API keys left in Credential Manager) - needs explicit proposal decision + release note; existing users with cloud provider must land on a valid local model, not on onboarding.
- Settings parse fallback `unwrap_or_default()` can silently reset a user to onboarding if a struct becomes strict; test with legacy fixture.
- `focus.rs` / `last_inserted` / `Preview` plumbing are entangled with removed features; careful removal needed (`live_cleanup::Preview` is still used by Home preview - decide if Home keeps `LiveCleanupPreview` or uses new last_dictation).
- i18n FR->ES touches every string; ES copy quality is a content task (prototype `data.js` has ES strings to reuse).
- dictum-cli + tests/cli.rs depend on providers/keychain; decide to rewrite local-only or drop the bin.
- Strict TDD + "never build": Rust tests only through build-repo.ps1 -TestRust; frontend `npm test`.
- PRIVACY.md/README claims (history, retention) become inaccurate until S9.

### Ready for Proposal
Yes. Open decisions for proposal: (1) confirm destructive drop of history/snippets tables + provider files; (2) keep or drop dictum-cli; (3) accent folding in vocabulary matching; (4) chaining order (frontend-first keeps app working vs backend-first deletion); (5) one-release keychain purge; (6) L2 (variants in Ollama prompt) now or later; (7) deferring commands.rs split.
