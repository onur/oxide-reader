# AGENTS.md

## Dev environment tips
- Run commands from the repo root: `api/` is the Rust workspace member, `ui/` is the only pnpm package.
- `pnpm install` installs UI dependencies; the pnpm version is pinned in `package.json`.
- `pnpm dev:api` serves the API on `:3000`; `pnpm dev:ui` serves the UI on `:5173` and proxies `/api`.
- Production UI builds are an installable PWA with an offline shell-only service worker; Vite dev does not register it. Service workers and install prompts require a secure context (HTTPS or localhost), so target HTTPS reverse-proxy deployments; the server itself provides plain HTTP with no TLS or auth changes.
- Every route added to the API must be OpenAPI-compatible. In `api/src/main.rs`, that means the handler carries `#[utoipa::path(...)]`, the route is registered with `Router::route(...)`, and `ApiDoc` lists the operation in `paths(...)` and its request and response types in `components(schemas(...))`. If any of these is missing, the route is absent from `/api/openapi.json`, so the typed client cannot call it, and `pnpm check:api` will not report the omission. A handler that `utoipa` cannot describe must be reshaped until it can; never register an unannotated route. The built-in `/api/docs` and `/api/openapi.json` endpoints are the only exceptions.
- API errors go through the `Error` enum and `Result` alias in `api/src/error.rs`. Add a variant there with a `thiserror` message and propagate it with `?`; prefer `#[from]` for a variant that wraps another error, since it also derives the `From` conversion. `#[from]` requires the wrapped error to be the variant's only field, so extra context such as a bind address goes in a small dedicated error type. Never build an error response by hand. `Error`'s `IntoResponse` maps `NotFound` to 404, `MethodNotAllowed` to 405, `BadRequest` to 400, and `Conflict` to 409; every other variant — including variants added later — falls to 500. Error bodies are the JSON `{"error": "..."}` described by `ErrorBody`, which every route documents for the error responses it returns.
- `ui/src/api.generated.d.ts` is generated from the OpenAPI document — never edit it by hand. Fix the Rust annotation, run `pnpm --filter ui generate:api`, and commit the regenerated file with the API change.
- Call the API only through `api` from `ui/src/api.ts` (`api.GET("/api/health")`); never hand-write `fetch` or response types.
- The UI (`ui/`) is React 19 with TypeScript and Vite; the React Compiler is enabled through `@rolldown/plugin-babel`, so write plain function components and hooks and reserve manual memoization for cases the compiler cannot cover. Do not add SolidJS patterns or dependencies.
- UI components follow shadcn (`components.json`, style `base-rhea`) and use Base UI primitives. Always use a component from the shadcn catalog (https://ui.shadcn.com/docs/components) when one fits instead of hand-writing it or adding another component library.
- Add shadcn components from `ui/` with `pnpm exec shadcn add <component>` (from the repo root: `pnpm --filter ui exec shadcn add <component>`). They land in `ui/components/ui` and are imported through the `@/` alias configured in `vite.config.ts` and the tsconfigs.
- Tailwind CSS v4 is configured in CSS: `ui/src/index.css` imports `tailwindcss`, `tw-animate-css`, and `shadcn/tailwind.css`; there is no `tailwind.config.js`.
- Biome formats JS/TS/JSON with 2-space indent and 100-column lines; Markdown is excluded.

## Testing instructions
- CI is defined in `.github/workflows/ci.yml` and runs on pull requests targeting `main`; run the same steps locally before pushing.
- `pnpm check` runs Biome lint and format checks, then every package's lint script (`pnpm lint`), including Oxlint for the UI; `pnpm format` applies the Biome fixes.
- `pnpm typecheck` runs each package's typecheck (the UI uses `tsc -b`); `pnpm test` runs each package's Vitest suite; `pnpm --filter ui build` builds the UI with `tsc -b && vite build`.
- `cargo test --workspace` runs the Rust tests, which live in `#[cfg(test)]` modules and use `tower::ServiceExt::oneshot` against the router.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Run `pnpm check:api` whenever the API surface changes to verify `api.generated.d.ts` is current.
- Vitest defaults to the `node` environment: put `// @vitest-environment jsdom` on the first line of DOM/component tests. `ui/src/test/setup.ts` configures React's `act` environment and cleans up rendered roots after each test. Keep component tests next to the component (`ui/components/<name>.test.tsx`) and app-level tests in `ui/src/`; render through `render` from `ui/src/test/render.tsx` (`createRoot` inside `act`), mock the API with `vi.mock("@/src/api")`, and put shared test helpers in `ui/src/test/`.
- Add or update tests for the code you change, even if nobody asked.

## PR instructions
- Title format: `PAMP-<issue-number> <Imperative summary>`, for example `PAMP-86 Add API client`.
- Keep an API change and the regenerated `ui/src/api.generated.d.ts` in the same commit.
- Before committing, run `pnpm check`, `pnpm typecheck`, `pnpm test`, `pnpm --filter ui build`, `cargo fmt --all --check`, and `cargo clippy --workspace --all-targets -- -D warnings`; add `pnpm check:api` when the API changed.
