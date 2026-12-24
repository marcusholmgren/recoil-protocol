
## ADR-001: Kärnarkitektur för *Recoil Protocol* (Bevy + WASM)

* **Status:** Förslag (Redo för implementation)
* **Datum:** 2026-12-24
* **Beslutsfattare:** Projektägare & AI-agent (Claude Code)

### 1. Kontext

Vi bygger ett ambitiöst 2D-taktikspel i Rust med Bevy som ska köras smidigt i en vanlig webbläsare (WebAssembly). Spelet är lokalt 2-spelarläge (Pass-and-Play) med turbaserad planering och simultan, deterministisk exekvering. Projektet ska implementeras iterativt av en AI-kodagent, vilket ställer höga krav på tydliga gränssnitt, minimala externa beroenden och hög testbarhet.

### 2. Beslut

#### A. Spelmotor & Byggkedja (WASM-first)

* **Motor:** Bevy (senaste stabila 0.15/0.16-versionen) med standardfunktioner anpassade för WebGL2/WebGPU i webbläsaren.
* **Byggverktyg:** `Trunk` för lokal utveckling (`trunk serve`) och produktionsbygge till statiska filer (`dist/`), enkelt att hosta på t.ex. GitHub Pages.
* **Inga externa bild- eller ljudfiler i MVP:** All grafik byggs procedurgenererat med Bevys inbyggda `Mesh2d`, `ColorMaterial` och `Gizmos` (för siktlinjer, räckvidd och rekylpilar). Det ger krispig vektorgrafik, minimal WASM-storlek och noll asset-loading-buggar.

#### B. Egen deterministisk simulering (Ingen extern fysikmotor)

* Vi använder **inte** `avian2d` eller `rapier2d`.
* Brädet representeras med **axiella hex-koordinater** `(q, r)` i en ren Rust-datastruktur (`HexGrid`).
* Simuleringsfasen körs i en deterministisk `FixedUpdate`-loop uppdelad i tydliga sub-faser (t.ex. `Move -> Fire -> ResolveCollisions -> CheckExplosions`) med interpolerad visuell animation mellan hex-positioner.
* **Varför:** 100 % reproducerbara utfall, enkel förhandsgranskning av rekyl/studsar under planeringsfasen, och noll risk för fysikmotor-jitter.

#### C. Strikt tillståndsmaskin (`Bevy States`)

Spelets livscykel styrs av en toppnivå-enum `GameState`:

1. `MainMenu`
2. `PlanningP1` (Input låst till Spelare 1:s enheter)
3. `HandoffToP2` (Mellanskärm som döljer Spelare 1:s valda order)
4. `PlanningP2` (Input låst till Spelare 2:s enheter)
5. `Resolving` (Input låst; simuleringen spelas upp visuellt)
6. `GameOver`

#### D. Separation av Simulering och Rendering (Headless-testbarhet)

* **Kärnlogik (`src/sim/`):** Ren Rust (eller minimal Bevy ECS utan `RenderPlugin`/`WindowPlugin`) som hanterar hex-matematik, raycasting för lasrar, rekyl-kollisioner och terrängskada.
* **Presentation (`src/render/` & `src/ui/`):** Läser state från simuleringen och uppdaterar `Transform`, `Mesh2d`, `Gizmos` och `bevy_ui`.
* **Krav på testning:** All spellogik i `src/sim/` ska kunna verifieras med vanliga `cargo test`-sviter (t.ex. *"Om Rail-Strider skjuter mot en vägg bakom sig tar den 1 kollisionsskada"*).

### 3. Konsekvenser

* **Positiva:**
* Claude Code kan utveckla och verifiera spelreglerna autonomt via `cargo test` utan att behöva starta webbläsaren för varje ändring.
* Extremt liten binärstorlek i WASM och stabila 60 FPS på alla enheter.
* Enkelt att bygga ut med en AI-motståndare eller online-multiplayer (JSON-serialiserade order per runda) längre fram eftersom simuleringen är deterministisk.


* **Negativa / Avvägningar:**
* Vi får skriva vår egen enkla hex-matematik och raycasting (ca 150–200 rader Rust), men det är välavgränsat och lätt att testa.
* `bevy_ui` kräver lite mer boilerplate än HTML/CSS, så vi håller HUD:en medvetet minimalistisk (rundräknare, vald mech, "Bekräfta drag"-knapp).
