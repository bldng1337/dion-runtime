import type { EventData, Interaction } from "@dion-js/runtime-types/runtime";
import { doAction } from "action";
import { ExtensionSetting, JobUI } from "./settings.js";

function encode<T>(data: T): string {
	return data === undefined || data === null ? "" : JSON.stringify(data);
}

export class Trigger<P = void> {
	constructor(
		public readonly name: string,
		private readonly handler: (payload: P) => Promise<void>,
	) {}

	/**
	 * Produce an `Interaction::Invoke` for use as a `Button.on_click` or a
	 * `TextInput.on_commit`.
	 */
	invoke(payload: P): Interaction {
		return {
			type: "Invoke",
			handler: this.name,
			payload: encode(payload),
		};
	}

	/** Called by the runtime with the decoded payload. */
	async run(payload: P): Promise<void> {
		return this.handler(payload);
	}
}

export function decodeTriggerPayload<P>(raw: string): P {
	return raw === "" || raw === null ? (undefined as P) : (JSON.parse(raw) as P);
}

export function toInvokeEvent(trigger: Trigger, payload: unknown): EventData {
	return {
		type: "Invoke",
		handler: trigger.name,
		payload: encode(payload),
	};
}

export interface JobContext {
	progress(status: string, fraction?: number): Promise<void>;
}

export class PeriodicTrigger extends Trigger<void> {
	readonly setting: ExtensionSetting<number>;

	constructor(
		name: string,
		options: {
			label: string;
			description?: string;
			defaultIntervalHours?: number;
		},
		handler: (job: JobContext) => Promise<void>,
	) {
		const job: JobContext = {
			progress: (status, fraction) =>
				doAction({
					type: "JobProgress",
					job: name,
					status,
					progress: fraction ?? null,
				}),
		};
		super(name, () => handler(job));
		this.setting = new ExtensionSetting<number>(
			`job:${name}`,
			options.defaultIntervalHours ?? 0,
			"Extension",
		)
			.setLabel(options.label)
			.setUI(new JobUI(name, options.description));
	}

	intervalHours(): Promise<number> {
		return this.setting.get();
	}
}
