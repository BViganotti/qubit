const { test, expect } = require("@playwright/test");

const TOKEN = "playwright-token";

async function openStudio(page) {
  await page.goto(`/?token=${TOKEN}`);
  await expect(page.locator("html")).toHaveAttribute("data-booted", "1");
}

test.describe("Qubit Studio", () => {
  test("opens, loads the Bell demo and simulates via SSE", async ({ page }) => {
    const consoleErrors = [];
    page.on("console", (message) => {
      if (message.type() === "error") consoleErrors.push(message.text());
    });
    await openStudio(page);
    await expect(page).toHaveTitle(/Qubit Studio/);
    await expect(page.locator("#example-select")).toHaveValue("bell");
    await expect(page.locator("#circuit-svg .gate-hit")).toHaveCount(4);

    await page.locator("#btn-run").click();
    await expect(page.locator("#status-pill")).toContainText("done", { timeout: 30000 });
    await expect(page.locator("#stat-norm")).toHaveText("1.000000000");
    await expect(page.locator("#diag-shots")).toHaveText("1024");
    await expect(page.locator("#diag-unitarity")).not.toHaveText("—");
    await expect(page.locator("#check-chip")).toContainText("pass");

    await page.locator('.tab[data-tab="histogram"]').click();
    await expect(page.locator("#histogram-canvas")).toBeVisible();
    await expect(page.locator("#histogram-list .hist-row")).toHaveCount(2);
    await expect(page.locator("#histogram-meta")).toContainText("1024 shots");

    await page.locator('.tab[data-tab="state"]').click();
    const max = await page.locator("#step-range").getAttribute("max");
    expect(Number(max)).toBeGreaterThan(0);
    await page.locator("#step-range").fill("1");
    await expect(page.locator("#state-step-chip")).toContainText("step 1");
    expect(consoleErrors).toEqual([]);
  });

  test("composes a gate and optimizes a QASM program", async ({ page }) => {
    await openStudio(page);
    await page.locator('.tab[data-tab="qasm"]').click();
    await page.locator("#qasm-editor").fill(
      "OPENQASM 2.0;\nqreg q[2];\ncreg c[1];\nh q[0];\nh q[0];\nx q[1];\nmeasure q[1] -> c[0];\n"
    );
    await page.locator("#btn-load-qasm").click();
    await expect(page.locator("#circuit-summary")).toContainText("4 ops");
    await page.locator("#btn-optimize").click();
    await expect(page.locator("#opt-report")).toContainText("unsupported");
    await expect(page.locator("#opt-report")).toContainText("2");
    await expect(page.locator("#circuit-summary")).toContainText("2 ops");

    await page.locator('.tab[data-tab="qasm"]').click();
    const qasm = await page.locator("#qasm-editor").inputValue();
    expect(qasm).toContain("x q[1];");
    expect(qasm).toContain("measure q[1] -> c[0];");
    expect(qasm).not.toContain("h q[0];\nh q[0];");
  });

  test("palette places a gate on a wire", async ({ page }) => {
    await openStudio(page);
    await page.locator('.tab[data-tab="qasm"]').click();
    await page.locator("#qasm-editor").fill("OPENQASM 2.0;\nqreg q[1];\n");
    await page.locator("#btn-load-qasm").click();
    await expect(page.locator("#circuit-summary")).toContainText("0 ops");
    await page.locator('.gate-btn[data-kind="h"]').click();
    const cell = page.locator("#circuit-svg .cell-hit").first();
    await cell.click({ force: true });
    await expect(page.locator("#circuit-summary")).toContainText("1 ops");
    await expect(page.locator("#circuit-svg .gate-hit")).toHaveCount(1);
    await page.locator("#btn-run").click();
    await expect(page.locator("#status-pill")).toContainText("done", { timeout: 30000 });
    await expect(page.locator("#probability-bars")).toContainText("50.00%");
  });
});
