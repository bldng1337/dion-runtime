import { mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "bun:test";
import { $ } from "bun";
import { gitDefaultBranch } from "../src/utils/github.ts";

test("gitDefaultBranch finds master in a repo without origin/HEAD", async () => {
	const dir = await mkdtemp(join(tmpdir(), "dion-branch-"));
	await $`git -C ${dir} init -q -b master`.quiet();
	await $`git -C ${dir} -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m init`.quiet();
	await $`git -C ${dir} checkout -q -b feature`.quiet();

	expect(await gitDefaultBranch(dir)).toBe("master");
});
