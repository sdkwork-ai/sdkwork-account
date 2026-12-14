import { defineConfig } from 'vite';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const ENVIRONMENT_ALIAS: Record<string, string> = { dev: 'development', prod: 'production' };
const deploymentProfile = process.env.SDKWORK_DEPLOYMENT_PROFILE ?? 'standalone';
const environment = ENVIRONMENT_ALIAS[process.env.SDKWORK_ENVIRONMENT ?? 'prod'] ?? 'production';
const runtimeProfileId = `${deploymentProfile}.${environment}`;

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
  plugins: [
    {
      // Dev shadow (BROWSER_RUNTIME_ENV_SPEC section 2-3): serve the
      // per-profile etc/browser source for public/runtime-env.json so a
      // deploy-time document cannot poison the dev server.
      name: 'sdkwork-account-pc-runtime-env-dev-shadow',
      configureServer(server) {
        server.middlewares.use('/runtime-env.json', (req, res, next) => {
          if (req.method !== 'GET' && req.method !== 'HEAD') {
            next();
            return;
          }
          const source = resolve(import.meta.dirname, 'etc', 'browser', `runtime-env.${runtimeProfileId}.json`);
          try {
            res.setHeader('Content-Type', 'application/json');
            res.end(readFileSync(source, 'utf8'));
          } catch {
            next();
          }
        });
      },
    },
  ],
});
