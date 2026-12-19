import type {
	Account,
	EventData,
	EventResult,
	Setting,
} from "@dion-js/runtime-types/runtime";
import type {
	Extension,
	ProxyRequest,
	ProxyResponse,
} from "@dion-js/runtime-types/extension";
import type { AuthAccount } from "./auth.ts";
import type { Component } from "./component.js";
import type { FeedComponent } from "./feed.js";
import { PeriodicTrigger, type Trigger } from "./trigger.js";
import {
	type EntrySettingHandle,
	type ExtensionSetting,
	type StoreSetting,
	SettingStore,
	type Settingvalues,
} from "./settings.js";

type bindable = { bind: (ext: DionExtension) => unknown }; //This is probably not really better than casting to any

// Store slot values cross the FFI boundary as JSON text. Parse them back to the
// original value shape (signals may carry objects/arrays/numbers). Fall back to
// the raw string when it isn't valid JSON so plain-string signals keep working.
function parseStoreValue(v: string): unknown {
	if (v === "") return v;
	try {
		return JSON.parse(v);
	} catch {
		return v;
	}
}

function findByName<T>(
	registry: Record<string, T>,
	name: string,
): T | undefined {
	for (const v of Object.values(registry)) {
		if (
			v !== null &&
			typeof v === "object" &&
			(name as unknown) === (v as { name?: string }).name
		) {
			return v;
		}
	}
	return undefined;
}

export abstract class DionExtension implements Extension {
	abstract settings: { [key: string]: ExtensionSetting<Settingvalues> };
	abstract accounts: { [key: string]: AuthAccount };
	abstract entrySettings: { [key: string]: EntrySettingHandle<Settingvalues> };
	searchSettings: { [key: string]: StoreSetting<Settingvalues> } = {};

	signals: { [key: string]: unknown } = {};
	// biome-ignore lint/suspicious/noExplicitAny: registry holds heterogeneous handlers
	components: { [key: string]: Component<any> } = {};
	// biome-ignore lint/suspicious/noExplicitAny: registry holds heterogeneous handlers
	feeds: { [key: string]: FeedComponent<any> } = {};
	// biome-ignore lint/suspicious/noExplicitAny: registry holds heterogeneous handlers
	triggers: { [key: string]: Trigger<any> } = {};

	async validate(acc: Account): Promise<Account | undefined> {
		const account = Object.values(this.accounts).find(
			(a) => a.domain === acc.domain && a.authType.type === acc.auth.type,
		);
		if (!account) return undefined;
		const data = await account.validate(account);
		if (data === undefined || data === null) return undefined;
		return {
			...account.getDefinition(),
			user_name: data.userName,
			cover: data.profilePic,
		};
	}

	async load() {
		for (const setting of Object.values(this.settings)) {
			await setting.register();
		}
		for (const account of Object.values(this.accounts)) {
			await account.register();
		}
		for (const trigger of Object.values(this.triggers)) {
			if (!(trigger instanceof PeriodicTrigger)) continue;
			try {
				await trigger.setting.register();
			} catch (e) {
				console.warn(`Job ${trigger.name} could not be registered: ${e}`);
			}
		}

		if ("browse" in this) this.browse = (this.browse as bindable).bind(this);
		if ("search" in this) this.search = (this.search as bindable).bind(this);
		if ("detail" in this) this.detail = (this.detail as bindable).bind(this);
		if ("refresh" in this) this.refresh = (this.refresh as bindable).bind(this);
		if ("source" in this) this.source = (this.source as bindable).bind(this);
		if ("handleUrl" in this)
			this.handleUrl = (this.handleUrl as bindable).bind(this);
		if ("mapEntry" in this)
			this.mapEntry = (this.mapEntry as bindable).bind(this);
		if ("onEntryActivity" in this)
			this.onEntryActivity = (this.onEntryActivity as bindable).bind(this);
		if ("mapSource" in this)
			this.mapSource = (this.mapSource as bindable).bind(this);
		this.onEvent = this.onEvent.bind(this);
		this.validate = this.validate.bind(this);
		if (this.handleProxy) this.handleProxy = this.handleProxy.bind(this);
		await this.onload();
	}

	async onEvent(data: EventData): Promise<EventResult | undefined> {
		switch (data.type) {
			case "LoadSlot": {
				const component = findByName(this.components, data.handler);
				if (!component) return undefined;
				const values: Record<string, unknown> = {};
				for (const [k, v] of Object.entries(data.values)) {
					switch (v.type) {
						case "Setting":
							values[k] = v.value.data;
							break;
						case "Store":
							values[k] = parseStoreValue(v.value);
							break;
					}
				}
				const customui = await component.run(data.static_data, values);
				return { type: "SlotContent", customui };
			}
			case "LoadPage": {
				const feed = findByName(this.feeds, data.handler);
				if (!feed) return undefined;
				const parsed =
					data.data === "" || data.data === null
						? undefined
						: JSON.parse(data.data);
				const res = await feed.run(parsed, data.page);
				return {
					type: "FeedPage",
					items: res.items,
					has_more: res.hasMore,
				};
			}
			case "Invoke": {
				const trigger = findByName(this.triggers, data.handler);
				if (!trigger) return undefined;
				const payload =
					data.payload === "" || data.payload === null
						? undefined
						: JSON.parse(data.payload);
				await trigger.run(payload);
				return undefined;
			}
		}
	}

	convertSettingStore(settings: Record<string, Setting>): SettingStore {
		const store = new SettingStore(settings);
		for (const setting of Object.values(this.searchSettings)) {
			setting.get(store);
		}
		return store;
	}

	async handleProxy?(request: ProxyRequest): Promise<ProxyResponse>;

	async onload(): Promise<void> {
		// Empty implementation - can be overridden by subclasses
	}
}
