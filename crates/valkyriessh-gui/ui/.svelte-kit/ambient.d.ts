
// this file is generated — do not edit it


/// <reference types="@sveltejs/kit" />

/**
 * This module provides access to environment variables that are injected _statically_ into your bundle at build time and are limited to _private_ access.
 * 
 * |         | Runtime                                                                    | Build time                                                               |
 * | ------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
 * | Private | [`$env/dynamic/private`](https://svelte.dev/docs/kit/$env-dynamic-private) | [`$env/static/private`](https://svelte.dev/docs/kit/$env-static-private) |
 * | Public  | [`$env/dynamic/public`](https://svelte.dev/docs/kit/$env-dynamic-public)   | [`$env/static/public`](https://svelte.dev/docs/kit/$env-static-public)   |
 * 
 * Static environment variables are [loaded by Vite](https://vitejs.dev/guide/env-and-mode.html#env-files) from `.env` files and `process.env` at build time and then statically injected into your bundle at build time, enabling optimisations like dead code elimination.
 * 
 * **_Private_ access:**
 * 
 * - This module cannot be imported into client-side code
 * - This module only includes variables that _do not_ begin with [`config.kit.env.publicPrefix`](https://svelte.dev/docs/kit/configuration#env) _and do_ start with [`config.kit.env.privatePrefix`](https://svelte.dev/docs/kit/configuration#env) (if configured)
 * 
 * For example, given the following build time environment:
 * 
 * ```env
 * ENVIRONMENT=production
 * PUBLIC_BASE_URL=http://site.com
 * ```
 * 
 * With the default `publicPrefix` and `privatePrefix`:
 * 
 * ```ts
 * import { ENVIRONMENT, PUBLIC_BASE_URL } from '$env/static/private';
 * 
 * console.log(ENVIRONMENT); // => "production"
 * console.log(PUBLIC_BASE_URL); // => throws error during build
 * ```
 * 
 * The above values will be the same _even if_ different values for `ENVIRONMENT` or `PUBLIC_BASE_URL` are set at runtime, as they are statically replaced in your code with their build time values.
 */
declare module '$env/static/private' {
	export const npm_config_globalconfig: string;
	export const ProgramData: string;
	export const ANTIGRAVITY_AGENT: string;
	export const ANTHROPIC_BASE_URL: string;
	export const DokanLibrary2_LibraryPath_x64: string;
	export const ACSetupSvcPort: string;
	export const ANTIGRAVITY_CSRF_TOKEN: string;
	export const ANTIGRAVITY_AGENTAPI_EXE: string;
	export const npm_config_global_prefix: string;
	export const TORCHINDUCTOR_CACHE_DIR: string;
	export const HOME: string;
	export const TMP: string;
	export const AGY_REQUIRE_AUTHENTICATED_UI_BOOTSTRAP: string;
	export const INIT_CWD: string;
	export const ACSvcPort: string;
	export const NODE_ENV: string;
	export const EFC_14776_1592913036: string;
	export const ALLUSERSPROFILE: string;
	export const npm_config_prefix: string;
	export const GHIDRA_INSTALL_DIR: string;
	export const ANTIGRAVITY_APP_DATA_DIR: string;
	export const ANTIGRAVITY_CONVERSATION_ID: string;
	export const LOCALAPPDATA: string;
	export const Git: string;
	export const ANTIGRAVITY_LS_ADDRESS: string;
	export const ANTIGRAVITY_LS_VERSION: string;
	export const ANTIGRAVITY_PROJECT_ID: string;
	export const HOMEPATH: string;
	export const USERNAME: string;
	export const ComSpec: string;
	export const DokanLibrary2: string;
	export const ANTIGRAVITY_SOURCE_METADATA: string;
	export const MSMPI_BIN: string;
	export const ANTIGRAVITY_TRAJECTORY_ID: string;
	export const APPDATA: string;
	export const chocolateyinstall: string;
	export const CHROME_MCP_NODE_PATH: string;
	export const CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS: string;
	export const CHROME_DEVTOOLS_MCP_JS: string;
	export const CHROME_DEVTOOLS_MCP_NO_CONFIG_DISCOVERY: string;
	export const npm_config_node_gyp: string;
	export const npm_config_init_module: string;
	export const CHROME_DEVTOOLS_MCP_NO_UPDATE_CHECKS: string;
	export const CLAUDE_CODE_MAX_CONTEXT_TOKENS: string;
	export const DriverData: string;
	export const COLOR: string;
	export const EDITOR: string;
	export const CommonProgramFiles: string;
	export const npm_config_local_prefix: string;
	export const DokanLibrary1_LibraryPath_x64: string;
	export const CommonProgramW6432: string;
	export const COMPUTERNAME: string;
	export const DokanLibrary1: string;
	export const DokanLibrary1_LibraryPath_x86: string;
	export const LOGONSERVER: string;
	export const GIT_PAGER: string;
	export const DokanLibrary2_LibraryPath_x86: string;
	export const EFC_14776_4126798990: string;
	export const GIT_EDITOR: string;
	export const HOMEDRIVE: string;
	export const JAVA_HOME: string;
	export const npm_config_cache: string;
	export const MSMPI_BENCHMARKS: string;
	export const NODE: string;
	export const npm_command: string;
	export const npm_config_noproxy: string;
	export const npm_config_npm_version: string;
	export const npm_config_userconfig: string;
	export const npm_config_user_agent: string;
	export const npm_execpath: string;
	export const npm_lifecycle_event: string;
	export const npm_lifecycle_script: string;
	export const npm_node_execpath: string;
	export const npm_package_json: string;
	export const npm_package_name: string;
	export const NUMBER_OF_PROCESSORS: string;
	export const OneDrive: string;
	export const OneDriveConsumer: string;
	export const OS: string;
	export const PAGER: string;
	export const PATH: string;
	export const PATHEXT: string;
	export const POWERSHELL_DISTRIBUTION_CHANNEL: string;
	export const PROCESSOR_ARCHITECTURE: string;
	export const PROCESSOR_IDENTIFIER: string;
	export const PROCESSOR_LEVEL: string;
	export const PROCESSOR_REVISION: string;
	export const ProgramFiles: string;
	export const TERM: string;
	export const ProgramW6432: string;
	export const PROMPT: string;
	export const PSModulePath: string;
	export const PUBLIC: string;
	export const PYTHONUTF8: string;
	export const RlsSvcPort: string;
	export const SESSIONNAME: string;
	export const SystemDrive: string;
	export const SystemRoot: string;
	export const TEMP: string;
	export const USERDOMAIN: string;
	export const USERDOMAIN_ROAMINGPROFILE: string;
	export const USERPROFILE: string;
	export const windir: string;
	export const ZES_ENABLE_SYSMAN: string;
	export const SVELTEKIT_FORK: string;
}

/**
 * This module provides access to environment variables that are injected _statically_ into your bundle at build time and are _publicly_ accessible.
 * 
 * |         | Runtime                                                                    | Build time                                                               |
 * | ------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
 * | Private | [`$env/dynamic/private`](https://svelte.dev/docs/kit/$env-dynamic-private) | [`$env/static/private`](https://svelte.dev/docs/kit/$env-static-private) |
 * | Public  | [`$env/dynamic/public`](https://svelte.dev/docs/kit/$env-dynamic-public)   | [`$env/static/public`](https://svelte.dev/docs/kit/$env-static-public)   |
 * 
 * Static environment variables are [loaded by Vite](https://vitejs.dev/guide/env-and-mode.html#env-files) from `.env` files and `process.env` at build time and then statically injected into your bundle at build time, enabling optimisations like dead code elimination.
 * 
 * **_Public_ access:**
 * 
 * - This module _can_ be imported into client-side code
 * - **Only** variables that begin with [`config.kit.env.publicPrefix`](https://svelte.dev/docs/kit/configuration#env) (which defaults to `PUBLIC_`) are included
 * 
 * For example, given the following build time environment:
 * 
 * ```env
 * ENVIRONMENT=production
 * PUBLIC_BASE_URL=http://site.com
 * ```
 * 
 * With the default `publicPrefix` and `privatePrefix`:
 * 
 * ```ts
 * import { ENVIRONMENT, PUBLIC_BASE_URL } from '$env/static/public';
 * 
 * console.log(ENVIRONMENT); // => throws error during build
 * console.log(PUBLIC_BASE_URL); // => "http://site.com"
 * ```
 * 
 * The above values will be the same _even if_ different values for `ENVIRONMENT` or `PUBLIC_BASE_URL` are set at runtime, as they are statically replaced in your code with their build time values.
 */
declare module '$env/static/public' {
	
}

/**
 * This module provides access to environment variables set _dynamically_ at runtime and that are limited to _private_ access.
 * 
 * |         | Runtime                                                                    | Build time                                                               |
 * | ------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
 * | Private | [`$env/dynamic/private`](https://svelte.dev/docs/kit/$env-dynamic-private) | [`$env/static/private`](https://svelte.dev/docs/kit/$env-static-private) |
 * | Public  | [`$env/dynamic/public`](https://svelte.dev/docs/kit/$env-dynamic-public)   | [`$env/static/public`](https://svelte.dev/docs/kit/$env-static-public)   |
 * 
 * Dynamic environment variables are defined by the platform you're running on. For example if you're using [`adapter-node`](https://github.com/sveltejs/kit/tree/main/packages/adapter-node) (or running [`vite preview`](https://svelte.dev/docs/kit/cli)), this is equivalent to `process.env`.
 * 
 * **_Private_ access:**
 * 
 * - This module cannot be imported into client-side code
 * - This module includes variables that _do not_ begin with [`config.kit.env.publicPrefix`](https://svelte.dev/docs/kit/configuration#env) _and do_ start with [`config.kit.env.privatePrefix`](https://svelte.dev/docs/kit/configuration#env) (if configured)
 * 
 * > [!NOTE] In `dev`, `$env/dynamic` includes environment variables from `.env`. In `prod`, this behavior will depend on your adapter.
 * 
 * > [!NOTE] To get correct types, environment variables referenced in your code should be declared (for example in an `.env` file), even if they don't have a value until the app is deployed:
 * >
 * > ```env
 * > MY_FEATURE_FLAG=
 * > ```
 * >
 * > You can override `.env` values from the command line like so:
 * >
 * > ```sh
 * > MY_FEATURE_FLAG="enabled" npm run dev
 * > ```
 * 
 * For example, given the following runtime environment:
 * 
 * ```env
 * ENVIRONMENT=production
 * PUBLIC_BASE_URL=http://site.com
 * ```
 * 
 * With the default `publicPrefix` and `privatePrefix`:
 * 
 * ```ts
 * import { env } from '$env/dynamic/private';
 * 
 * console.log(env.ENVIRONMENT); // => "production"
 * console.log(env.PUBLIC_BASE_URL); // => undefined
 * ```
 */
declare module '$env/dynamic/private' {
	export const env: {
		npm_config_globalconfig: string;
		ProgramData: string;
		ANTIGRAVITY_AGENT: string;
		ANTHROPIC_BASE_URL: string;
		DokanLibrary2_LibraryPath_x64: string;
		ACSetupSvcPort: string;
		ANTIGRAVITY_CSRF_TOKEN: string;
		ANTIGRAVITY_AGENTAPI_EXE: string;
		npm_config_global_prefix: string;
		TORCHINDUCTOR_CACHE_DIR: string;
		HOME: string;
		TMP: string;
		AGY_REQUIRE_AUTHENTICATED_UI_BOOTSTRAP: string;
		INIT_CWD: string;
		ACSvcPort: string;
		NODE_ENV: string;
		EFC_14776_1592913036: string;
		ALLUSERSPROFILE: string;
		npm_config_prefix: string;
		GHIDRA_INSTALL_DIR: string;
		ANTIGRAVITY_APP_DATA_DIR: string;
		ANTIGRAVITY_CONVERSATION_ID: string;
		LOCALAPPDATA: string;
		Git: string;
		ANTIGRAVITY_LS_ADDRESS: string;
		ANTIGRAVITY_LS_VERSION: string;
		ANTIGRAVITY_PROJECT_ID: string;
		HOMEPATH: string;
		USERNAME: string;
		ComSpec: string;
		DokanLibrary2: string;
		ANTIGRAVITY_SOURCE_METADATA: string;
		MSMPI_BIN: string;
		ANTIGRAVITY_TRAJECTORY_ID: string;
		APPDATA: string;
		chocolateyinstall: string;
		CHROME_MCP_NODE_PATH: string;
		CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS: string;
		CHROME_DEVTOOLS_MCP_JS: string;
		CHROME_DEVTOOLS_MCP_NO_CONFIG_DISCOVERY: string;
		npm_config_node_gyp: string;
		npm_config_init_module: string;
		CHROME_DEVTOOLS_MCP_NO_UPDATE_CHECKS: string;
		CLAUDE_CODE_MAX_CONTEXT_TOKENS: string;
		DriverData: string;
		COLOR: string;
		EDITOR: string;
		CommonProgramFiles: string;
		npm_config_local_prefix: string;
		DokanLibrary1_LibraryPath_x64: string;
		CommonProgramW6432: string;
		COMPUTERNAME: string;
		DokanLibrary1: string;
		DokanLibrary1_LibraryPath_x86: string;
		LOGONSERVER: string;
		GIT_PAGER: string;
		DokanLibrary2_LibraryPath_x86: string;
		EFC_14776_4126798990: string;
		GIT_EDITOR: string;
		HOMEDRIVE: string;
		JAVA_HOME: string;
		npm_config_cache: string;
		MSMPI_BENCHMARKS: string;
		NODE: string;
		npm_command: string;
		npm_config_noproxy: string;
		npm_config_npm_version: string;
		npm_config_userconfig: string;
		npm_config_user_agent: string;
		npm_execpath: string;
		npm_lifecycle_event: string;
		npm_lifecycle_script: string;
		npm_node_execpath: string;
		npm_package_json: string;
		npm_package_name: string;
		NUMBER_OF_PROCESSORS: string;
		OneDrive: string;
		OneDriveConsumer: string;
		OS: string;
		PAGER: string;
		PATH: string;
		PATHEXT: string;
		POWERSHELL_DISTRIBUTION_CHANNEL: string;
		PROCESSOR_ARCHITECTURE: string;
		PROCESSOR_IDENTIFIER: string;
		PROCESSOR_LEVEL: string;
		PROCESSOR_REVISION: string;
		ProgramFiles: string;
		TERM: string;
		ProgramW6432: string;
		PROMPT: string;
		PSModulePath: string;
		PUBLIC: string;
		PYTHONUTF8: string;
		RlsSvcPort: string;
		SESSIONNAME: string;
		SystemDrive: string;
		SystemRoot: string;
		TEMP: string;
		USERDOMAIN: string;
		USERDOMAIN_ROAMINGPROFILE: string;
		USERPROFILE: string;
		windir: string;
		ZES_ENABLE_SYSMAN: string;
		SVELTEKIT_FORK: string;
		[key: `PUBLIC_${string}`]: undefined;
		[key: `${string}`]: string | undefined;
	}
}

/**
 * This module provides access to environment variables set _dynamically_ at runtime and that are _publicly_ accessible.
 * 
 * |         | Runtime                                                                    | Build time                                                               |
 * | ------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
 * | Private | [`$env/dynamic/private`](https://svelte.dev/docs/kit/$env-dynamic-private) | [`$env/static/private`](https://svelte.dev/docs/kit/$env-static-private) |
 * | Public  | [`$env/dynamic/public`](https://svelte.dev/docs/kit/$env-dynamic-public)   | [`$env/static/public`](https://svelte.dev/docs/kit/$env-static-public)   |
 * 
 * Dynamic environment variables are defined by the platform you're running on. For example if you're using [`adapter-node`](https://github.com/sveltejs/kit/tree/main/packages/adapter-node) (or running [`vite preview`](https://svelte.dev/docs/kit/cli)), this is equivalent to `process.env`.
 * 
 * **_Public_ access:**
 * 
 * - This module _can_ be imported into client-side code
 * - **Only** variables that begin with [`config.kit.env.publicPrefix`](https://svelte.dev/docs/kit/configuration#env) (which defaults to `PUBLIC_`) are included
 * 
 * > [!NOTE] In `dev`, `$env/dynamic` includes environment variables from `.env`. In `prod`, this behavior will depend on your adapter.
 * 
 * > [!NOTE] To get correct types, environment variables referenced in your code should be declared (for example in an `.env` file), even if they don't have a value until the app is deployed:
 * >
 * > ```env
 * > MY_FEATURE_FLAG=
 * > ```
 * >
 * > You can override `.env` values from the command line like so:
 * >
 * > ```sh
 * > MY_FEATURE_FLAG="enabled" npm run dev
 * > ```
 * 
 * For example, given the following runtime environment:
 * 
 * ```env
 * ENVIRONMENT=production
 * PUBLIC_BASE_URL=http://example.com
 * ```
 * 
 * With the default `publicPrefix` and `privatePrefix`:
 * 
 * ```ts
 * import { env } from '$env/dynamic/public';
 * console.log(env.ENVIRONMENT); // => undefined, not public
 * console.log(env.PUBLIC_BASE_URL); // => "http://example.com"
 * ```
 * 
 * ```
 * 
 * ```
 */
declare module '$env/dynamic/public' {
	export const env: {
		[key: `PUBLIC_${string}`]: string | undefined;
	}
}
