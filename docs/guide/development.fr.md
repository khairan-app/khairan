*[← README](../../README.fr.md) · [English](development.md)*

# Architecture et développement

## Architecture

```
audio/KhairanAudio/   sidecar Swift : capture Core Audio (process tap de l'app de l'appel,
                     micro HAL), annulation d'écho WebRTC, VAD Silero, ASR Parakeet v3 et
                     Canary (FluidAudio), diarisation → JSON lines
crates/khairan-audio-linux/
                     sidecar Rust pour Linux, même protocole : capture PulseAudio / PipeWire
                     (flux de l'app de l'appel, micro), annulation d'écho WebRTC, VAD Silero,
                     ASR Parakeet v3 et Canary (sherpa-onnx), diarisation, calendrier EDS
crates/khairan-audio-windows/
                     sidecar Rust pour Windows (préversion, pas encore essayé sur une vraie
                     machine) : capture WASAPI (processus de l'app de l'appel, micro), même chaîne
crates/khairan-audio-common/
                     Rust : la partie de ces sidecars indépendante du système (protocole,
                     modèles, chaîne de traitement, filtres, annulation d'écho, WAV, import)
crates/khairan-aec/   Rust : cette annulation d'écho, en bibliothèque pour le sidecar Swift
crates/khairan-core/  Rust : SQLite (WAL + FTS5), file de tâches, mot d'appel, anti-écho,
                     adaptateurs d'agent, politique lecture seule, compte rendu, contexte
crates/khairan-protocol/
                     Rust : types du protocole du sidecar, partagés par le cœur et le
                     sidecar Linux
crates/khairan-llm/   assistant de l'IA locale (`khairan-llm`, llama.cpp) : rédige les comptes
                     rendus hors ligne, bloc JSON contraint à son schéma
crates/khairan-cli/   CLI `khairan` : ask, doctor, init, export, mcp, serve, replay, simulate
app/src-tauri/       app Tauri 2 (barre de menu, notifications, raccourcis globaux)
app/ui/              interface Svelte 5 + Vite
agent/               consignes, procédures et skill de l'agent, politique lecture seule
fixtures/            réunion synthétique de 45 min, faux CLI d'agent et fichiers de référence du protocole du sidecar pour les tests
docs/                contrats entre composants, adaptateurs d'agent, spikes, passation
```

## Développement

```bash
make test        # Rust (unitaires, acceptation, perf), Swift (macOS), Vitest, Playwright
make serve       # interface + vrai cœur dans le navigateur : l'adresse affichée (http://127.0.0.1:4180/?backend=http&token=…)
make simulate    # rejoue la réunion d'exemple dans tout le pipeline (faux agent, dossier .dev-home)
make dev         # app avec rechargement à chaud, sidecar simulé, faux agent
cd app/ui && npm run dev   # l'interface seule, avec des données d'exemple
```

Les interfaces entre composants sont décrites dans [`docs/contracts.md`](../contracts.md),
les CLI d'agent dans [`docs/adapters.md`](../adapters.md), le plan initial dans
[`PLAN.md`](../../PLAN.md), l'état du projet dans [`docs/HANDOFF.md`](../HANDOFF.md).

Ce que Khairan 2.x garde stable pour vos scripts et vos outils (fichiers `.khairan`, outils du
serveur MCP, CLI `khairan`, réglages d'équipe, exports) et ce qui reste interne (backend HTTP,
protocole du sidecar, schéma de la base) : [`docs/contracts.md`, Compatibility](../contracts.md#compatibility)
(en anglais).
