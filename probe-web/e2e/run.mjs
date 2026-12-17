import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { createHash } from "node:crypto"
import { once } from "node:events"
import { createInterface } from "node:readline"
import { fileURLToPath } from "node:url"
import { chromium, webkit, devices } from "playwright"
import { category, compareSockets, observe } from "./diagnostics.mjs"
import { samples } from "./samples.mjs"

const binary = fileURLToPath(new URL("../target/dist/clipleaf-probe-web", import.meta.url))
const message = "来自电脑的文字\nClipLeaf 互传"
const phone = devices["iPhone 13"]

async function timed(label, action) {
  const start = performance.now()
  try {
    const result = await action()
    console.log(`  通过  ${label}  ${Math.round(performance.now() - start)} ms`)
    return result
  } catch (error) {
    console.error(`  失败  ${label}  ${Math.round(performance.now() - start)} ms`)
    throw error
  }
}

async function deadline(promise, ms, description) {
  let timer
  try {
    return await Promise.race([
      promise,
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error(description)), ms)
      })
    ])
  } finally {
    clearTimeout(timer)
  }
}

async function connectionResult(page, control = false) {
  try {
    await page.waitForFunction(control => {
      const value = document.querySelector("#status").textContent
      return ["已连接", "口令错误", "口令已使用"].includes(value) ||
        value.startsWith("无法连接") || (control && value.includes("正在重试"))
    }, control, { timeout: control ? 75_000 : 150_000 })
  } catch (error) {
    const result = category(await page.locator("#status").textContent())
    if (control && error.name === "TimeoutError") return `等待超时（${result}）`
    console.error("等待连接超时", result)
    throw error
  }
  assert.ok(!new URL(page.url()).hash, "地址栏仍含二维码片段")
  return category(await page.locator("#status").textContent())
}

async function open(browser, url, expected) {
  const page = await browser.newPage(phone)
  observe(page)
  await page.goto(url.href)
  assert.equal(await page.evaluate(() => window.isSecureContext), false)
  assert.equal(await connectionResult(page), expected)
  return page
}

async function diagnose(browser, wrong) {
  const fragment = new URLSearchParams(wrong.hash.slice(1))
  const relay = new URL(fragment.get("relay"))
  assert.ok(!relay.hostname.endsWith("."), "二维码中的中继主机仍带尾点")
  const page = await browser.newPage(phone)
  try {
    observe(page)
    await page.goto(new URL("/index.html", wrong).href)
    await deadline(compareSockets(page, relay), 20_000, "直接 WebSocket 对照超时")
    relay.hostname += "."
    fragment.set("relay", relay.href)
    const original = new URL(wrong)
    original.hash = fragment.toString()
    const start = performance.now()
    await page.goto(original.href)
    const result = await connectionResult(page, true)
    console.log(`    ${relay.hostname}（带尾点） iroh 对照  ${result}  ${Math.round(performance.now() - start)} ms`)
    assert.notEqual(result, "已连接", "电脑接受了错误口令")
  } finally {
    await page.close()
  }
}

async function denied(browser, url, reason) {
  const page = await open(browser, url, reason)
  assert.equal(await page.locator("#choose").isDisabled(), true)
  assert.equal(await page.locator("#inbox").isVisible(), false)
  await page.close()
}

async function checkMessage(page) {
  await page.locator("#inbox").waitFor({ state: "visible", timeout: 60_000 })
  assert.equal(await page.locator("#received").inputValue(), message)
}

async function transfer(page, sample, report) {
  const { buffer, mimeType, name } = sample
  const digest = createHash("sha256").update(buffer).digest("hex")
  if (mimeType === "text/plain") {
    await page.locator("#text").fill(buffer.toString())
    await page.locator("#send").click()
  } else {
    const [chooser] = await Promise.all([
      page.waitForEvent("filechooser"),
      page.locator("#choose").click()
    ])
    await chooser.setFiles(sample)
  }
  await page.waitForFunction(filename => {
    const result = document.querySelector("#result").textContent
    return result === "已发送 " + filename || result.startsWith("发送失败")
  }, name, { timeout: 360_000 })
  assert.equal(await page.locator("#result").textContent(), "已发送 " + name)
  assert.equal(await page.locator("#result").getAttribute("data-sha256"), digest)
  assert.equal(await page.locator("#progress").evaluate(el => el.value), buffer.length)
  const record = await deadline(report, 5000, "未收到电脑端记录")
  assert.equal(record.name, name)
  assert.equal(record.mime, mimeType)
  assert.equal(record.size, buffer.length)
  assert.equal(record.sha256, digest)
  console.log(`        电脑接收 ${record.ms} ms  SHA-256 ${digest}`)
}

async function verify(browser, url, reports) {
  const wrong = new URL(url)
  const fragment = new URLSearchParams(wrong.hash.slice(1))
  const token = fragment.get("token")
  assert.ok(/^[0-9a-f]{32}$/.test(token), "扫码口令格式错误")
  fragment.set("token", (token[0] === "0" ? "1" : "0") + token.slice(1))
  wrong.hash = fragment.toString()
  await diagnose(browser, wrong)
  await timed("拒绝错误口令（无尾点）", () => denied(browser, wrong, "口令错误"))
  const page = await timed("扫码连接", () => open(browser, url, "已连接"))
  await timed("收到电脑文字", () => checkMessage(page))
  await timed("拒绝第二个浏览器复用口令", async () => {
    const second = await browser.browserType().launch()
    try {
      await denied(second, url, "口令已使用")
    } finally {
      await second.close()
    }
  })
  for (const sample of samples) {
    await timed(`${sample.name}（${sample.buffer.length} 字节）`, () =>
      transfer(page, sample, reports.get(sample.name).promise))
  }
  await timed("刷新后重连并接收文字", async () => {
    assert.equal(await page.evaluate(value =>
      Object.values(sessionStorage).some(item => item.includes(value)), token), false)
    await page.reload()
    assert.equal(await connectionResult(page), "已连接")
    await checkMessage(page)
  })
}

async function readHost(host, ready, reports) {
  for await (const line of createInterface({ input: host.stdout })) {
    if (line.startsWith("扫码地址 ")) ready.resolve(new URL(line.slice(5)))
    if (line.startsWith("{")) {
      const record = JSON.parse(line)
      assert.ok(reports.has(record.name), "电脑收到的文件名不符")
      reports.get(record.name).resolve(record)
    }
  }
  throw new Error("电脑端输出提前结束")
}

async function run(engine) {
  console.log(`\n${engine.name()} · iPhone 13`)
  const browser = await engine.launch()
  const host = spawn(binary, ["--port", "0", "--text", message], { stdio: ["ignore", "pipe", "inherit"] })
  const ready = Promise.withResolvers()
  const reports = new Map(samples.map(sample => [sample.name, Promise.withResolvers()]))
  const exit = once(host, "exit")
  const stopped = Promise.race([
    readHost(host, ready, reports),
    exit.then(([code, signal]) => { throw new Error(`电脑端提前退出（${signal ?? code}）`) })
  ])
  try {
    const url = await timed("启动电脑端并连接中继", () =>
      deadline(Promise.race([ready.promise, stopped]), 110_000, "电脑端启动超时"))
    await Promise.race([verify(browser, url, reports), stopped])
  } finally {
    if (host.kill()) await exit
    await browser.close()
  }
}

const engines = { chromium, webkit }
const requested = process.argv.slice(2)
const selection = requested.length ? requested : Object.keys(engines)
for (const name of selection) {
  if (!Object.hasOwn(engines, name)) throw new Error("浏览器参数应为 chromium 或 webkit")
}
for (const name of selection) {
  try {
    await run(engines[name])
  } catch (error) {
    console.error(String(error.stack ?? error).replace(/(?:https?|wss?):\/\/\S+|[0-9a-f]{32,}/gi, "[已隐藏]"))
    process.exitCode = 1
  }
}
