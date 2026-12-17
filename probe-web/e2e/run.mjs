import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { createHash, randomBytes } from "node:crypto"
import { readFile, writeFile, unlink } from "node:fs/promises"
import { once } from "node:events"
import { createInterface } from "node:readline"
import { fileURLToPath } from "node:url"
import { chromium, webkit, devices } from "playwright"
import { category, compareSockets, observe } from "./diagnostics.mjs"
import { samples } from "./samples.mjs"

const binary = fileURLToPath(new URL("../target/dist/clipleaf-probe-web", import.meta.url))
const downloadName = "download.bin"
const downloadPath = fileURLToPath(new URL("../target/" + downloadName, import.meta.url))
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
      return value.startsWith("已连接 · ") || ["口令错误", "口令已使用"].includes(value) ||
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

async function transfer(page, sample, reports, path) {
  const { buffer, mimeType, name } = sample
  const digest = createHash("sha256").update(buffer).digest("hex")
  const start = performance.now()
  let download
  if (sample.download) {
    await page.locator("#shared").waitFor()
    assert.ok((await page.locator("#filename").textContent()).includes(name))
    assert.equal(reports.get(name).received, undefined)
    download = new Promise(resolve => page.once("download", resolve))
    await page.locator("#download").click()
  } else if (name === "测速.bin") {
    await page.locator("#test").click()
  } else if (mimeType === "text/plain") {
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
    return (result.includes(filename) && result.startsWith("已")) || result.includes("失败")
  }, name, { timeout: 360_000 })
  const result = page.locator("#result")
  assert.ok((await result.textContent()).startsWith("已"), await result.textContent())
  assert.equal(await result.getAttribute("data-path"), path)
  assert.equal(await result.getAttribute("data-sha256"), digest)
  assert.equal(await page.locator("#progress").evaluate(el => el.value), buffer.length)
  const ms = performance.now() - start
  if (download) {
    const saved = await deadline(download, 30000, "未触发浏览器下载")
    assert.equal(saved.suggestedFilename(), name)
    const bytes = await readFile(await saved.path())
    assert.equal(createHash("sha256").update(bytes).digest("hex"), digest)
  }
  const record = await deadline(reports.get(name).promise, 10000, "未收到电脑端记录")
  assert.equal(record.path, path)
  assert.equal(record.direction, sample.download ? "download" : "upload")
  assert.ok(record.bytesPerSecond > 0)
  assert.equal(record.name, name)
  assert.equal(record.mime, mimeType)
  assert.equal(record.size, buffer.length)
  assert.equal(record.sha256, digest)
  console.log(`        ${path} 网页 ${(buffer.length * 1000 / ms / 1048576).toFixed(2)} MiB/s，电脑 ${record.ms} ms · ${(record.bytesPerSecond / 1048576).toFixed(2)} MiB/s，SHA-256 ${digest}`)
}

async function checkRoute(page, browser, forced) {
  const supported = await page.evaluate(() => typeof RTCPeerConnection === "function")
  const linuxWithoutRtc = process.platform === "linux" && browser.browserType().name() === "webkit" && !supported
  if (forced || linuxWithoutRtc) {
    const reason = forced ? "网址指定中转" : "浏览器没有 RTCPeerConnection"
    await page.waitForFunction(value => document.querySelector("#route").textContent === value, reason)
    assert.equal(await page.locator("#status").textContent(), "已连接 · 中转")
    console.log(`  ${reason}，验证中转`)
    return "relay"
  }
  assert.ok(supported, "浏览器没有 RTCPeerConnection，无法验证直连")
  await page.waitForFunction(() => document.querySelector("#status").textContent === "已连接 · 直连", null, { timeout: 45000 })
  return "direct"
}

async function verify(browser, url, reports, forced) {
  if (forced) url.search = "?relay"
  const wrong = new URL(url)
  const fragment = new URLSearchParams(wrong.hash.slice(1))
  const token = fragment.get("token")
  assert.ok(/^[0-9a-f]{32}$/.test(token), "扫码口令格式错误")
  fragment.set("token", (token[0] === "0" ? "1" : "0") + token.slice(1))
  wrong.hash = fragment.toString()
  if (!forced) await diagnose(browser, wrong)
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
  const path = await timed("确认线路", () => checkRoute(page, browser, forced))
  const files = forced ? samples.slice(0, 2) : samples
  const download = { name: downloadName, buffer: await readFile(downloadPath), mimeType: "application/octet-stream", download: true }
  const test = { name: "测速.bin", buffer: Buffer.alloc((path === "direct" ? 20 : 2) * 1048576), mimeType: "application/octet-stream" }
  for (const sample of [...files, download, test]) {
    await timed(`${sample.name}（${sample.buffer.length} 字节）`, () =>
      transfer(page, sample, reports, sample.mimeType === "text/plain" ? "relay" : path))
  }
  await timed("刷新后重连并接收文字", async () => {
    assert.equal(await page.evaluate(value =>
      Object.values(sessionStorage).some(item => item.includes(value)), token), false)
    await page.reload()
    assert.equal(await connectionResult(page), "已连接")
    await checkMessage(page)
    assert.equal(await checkRoute(page, browser, forced), path)
  })
}

async function readHost(host, ready, reports) {
  for await (const line of createInterface({ input: host.stdout })) {
    if (line.startsWith("扫码地址 ")) ready.resolve(new URL(line.slice(5)))
    if (/^(网页 |电脑 WebRTC |手机候选 |直连成功 |本机候选 |绑定 UDP |忽略 )/.test(line)) console.log("   ", line)
    if (line.startsWith("{")) {
      const record = JSON.parse(line)
      assert.ok(reports.has(record.name), "电脑收到的文件名不符")
      const report = reports.get(record.name)
      assert.ok(!report.received, "重复传输")
      report.received = true
      report.resolve(record)
    }
  }
  throw new Error("电脑端输出提前结束")
}

async function run(engine, forced) {
  console.log(`\n${engine.name()} · iPhone 13`)
  const browser = await engine.launch()
  const host = spawn(binary, ["--port", "0", "--text", message, "--file", downloadPath], { stdio: ["ignore", "pipe", "inherit"] })
  const ready = Promise.withResolvers()
  const names = [...samples.map(sample => sample.name), "测速.bin", downloadName]
  const reports = new Map(names.map(name => [name, Promise.withResolvers()]))
  const exit = once(host, "exit")
  const stopped = Promise.race([
    readHost(host, ready, reports),
    exit.then(([code, signal]) => { throw new Error(`电脑端提前退出（${signal ?? code}）`) })
  ])
  try {
    const url = await timed("启动电脑端并连接中继", () =>
      deadline(Promise.race([ready.promise, stopped]), 110_000, "电脑端启动超时"))
    await Promise.race([verify(browser, url, reports, forced), stopped])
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
await writeFile(downloadPath, randomBytes(1048576 + 37), { flag: "wx" })
try {
  for (const name of selection) {
    for (const forced of [false, true]) {
      try {
        await timed(forced ? "强制中转" : "自动选路", () => run(engines[name], forced))
      } catch (error) {
        console.error(String(error.stack ?? error).replace(/(?:https?|wss?):\/\/\S+|[0-9a-f]{32,}/gi, "[已隐藏]"))
        process.exitCode = 1
      }
    }
  }
} finally {
  await unlink(downloadPath)
}
