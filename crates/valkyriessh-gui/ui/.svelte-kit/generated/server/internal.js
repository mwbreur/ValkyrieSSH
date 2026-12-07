
import root from '../root.js';
import { set_building, set_prerendering } from '$app/env/internal';
import { set_assets } from '$app/paths/internal/server';
import { set_manifest, set_read_implementation } from '__sveltekit/server';
import { set_private_env, set_public_env } from '../../../node_modules/@sveltejs/kit/src/runtime/shared-server.js';
import error from '../shared/error-template.js';

export const options = {
	app_template_contains_nonce: false,
	async: false,
	csp: {"mode":"auto","directives":{"upgrade-insecure-requests":false,"block-all-mixed-content":false},"reportOnly":{"upgrade-insecure-requests":false,"block-all-mixed-content":false}},
	csrf_check_origin: true,
	csrf_trusted_origins: [],
	embedded: false,
	env_public_prefix: 'PUBLIC_',
	env_private_prefix: '',
	hash_routing: false,
	hooks: null, // added lazily, via `get_hooks`
	preload_strategy: "modulepreload",
	root,
	service_worker: false,
	service_worker_options: undefined,
	server_error_boundaries: false,
	templates: {
		app: ({ head, body, assets, nonce, env }) => "<!doctype html>\r\n<html lang=\"en\" data-theme=\"dark\">\r\n  <head>\r\n    <meta charset=\"utf-8\" />\r\n    <link rel=\"icon\" type=\"image/png\" href=\"" + assets + "/valkyrie-icon.png\" />\r\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\r\n    <script>\r\n      // No-FOUC: paint the persisted theme before first frame. Mirrors the\r\n      // localStorage copy the theme store keeps; defaults to dark (tech-gui.md §5.1).\r\n      (function () {\r\n        try {\r\n          var t = localStorage.getItem('valkyriessh-theme');\r\n          document.documentElement.setAttribute('data-theme', t === 'light' ? 'light' : 'dark');\r\n        } catch (e) {\r\n          document.documentElement.setAttribute('data-theme', 'dark');\r\n        }\r\n        // Reserve the overlay title-bar inset only on macOS (--titlebar-h), where the\r\n        // window uses an overlay title bar with the traffic lights drawn over the app.\r\n        try {\r\n          if (/Mac/.test(navigator.userAgent)) {\r\n            document.documentElement.setAttribute('data-os', 'macos');\r\n          }\r\n        } catch (e) {}\r\n      })();\r\n    </script>\r\n    " + head + "\r\n  </head>\r\n  <body data-sveltekit-preload-data=\"hover\">\r\n    <div style=\"display: contents\">" + body + "</div>\r\n  </body>\r\n</html>\r\n",
		error
	},
	version_hash: "rr1yxr"
};

export async function get_hooks() {
	let handle;
	let handleFetch;
	let handleError;
	let handleValidationError;
	let init;
	

	let reroute;
	let transport;
	

	return {
		handle,
		handleFetch,
		handleError,
		handleValidationError,
		init,
		reroute,
		transport
	};
}

export { set_assets, set_building, set_manifest, set_prerendering, set_private_env, set_public_env, set_read_implementation };
