import { defineConfig } from 'vite';

/**
 * This app previously ran on Vite defaults (no config file), so the build had no place to pin the
 * React runtime. `resolve.dedupe` keeps `react` and `react-dom` — including subpath imports such as
 * `react/jsx-runtime` — on this application root's copy for every importer, including source-linked
 * workspace packages that would otherwise resolve their own React install. Two React instances make
 * every hook in the second copy read a null dispatcher and fail with
 * "Cannot read properties of null (reading 'useId')".
 *
 * Only `resolve` is declared here; every other option intentionally keeps its Vite default.
 */
export default defineConfig({
  resolve: {
    dedupe: ['react', 'react-dom'],
  },
});
