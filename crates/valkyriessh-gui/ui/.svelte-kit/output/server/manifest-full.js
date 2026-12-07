export const manifest = (() => {
function __memo(fn) {
	let value;
	return () => value ??= (value = fn());
}

return {
	appDir: "_app",
	appPath: "_app",
	assets: new Set(["logo.svg","valkyrie-icon.png"]),
	mimeTypes: {".svg":"image/svg+xml",".png":"image/png"},
	_: {
		client: {start:"_app/immutable/entry/start.BtX3rr9w.js",app:"_app/immutable/entry/app.CwIPp5vL.js",imports:["_app/immutable/entry/start.BtX3rr9w.js","_app/immutable/chunks/B4-FEJkd.js","_app/immutable/chunks/BOdBQlR8.js","_app/immutable/entry/app.CwIPp5vL.js","_app/immutable/chunks/ZcHAif5R.js","_app/immutable/chunks/BOdBQlR8.js","_app/immutable/chunks/BDw1Iw6Q.js"],stylesheets:[],fonts:[],uses_env_dynamic_public:false},
		nodes: [
			__memo(() => import('./nodes/0.js')),
			__memo(() => import('./nodes/1.js')),
			__memo(() => import('./nodes/2.js'))
		],
		remotes: {
			
		},
		routes: [
			{
				id: "/",
				pattern: /^\/$/,
				params: [],
				page: { layouts: [0,], errors: [1,], leaf: 2 },
				endpoint: null
			}
		],
		prerendered_routes: new Set([]),
		matchers: async () => {
			
			return {  };
		},
		server_assets: {}
	}
}
})();
