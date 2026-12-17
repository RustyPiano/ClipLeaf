import { Direct } from "./direct.js"
import { readJSON, writeJSON, transfer, speed } from "./transfer.js"

const element = id => document.getElementById(id)
const status = element("status")
const controls = element("controls")
const file = element("file")
const text = element("text")
const progress = element("progress")
const result = element("result")
const received = element("received")
const storageKey = "clipleaf.probe"
let session
let sending = false

function credentials() {
  if (!invite.size) {
    const saved = sessionStorage.getItem(storageKey)
    if (!saved) throw new Error("请扫描电脑上的二维码")
    return JSON.parse(saved)
  }

  const id = invite.get("id")
  const relay = invite.get("relay")
  const token = invite.get("token")
  invite.delete("token")
  if (!id || !relay || !token) throw new Error("二维码信息不完整")
  const bytes = crypto.getRandomValues(new Uint8Array(32))
  const key = Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("")
  sessionStorage.setItem(storageKey, JSON.stringify({ id, relay, key }))
  return { id, relay, key, token }
}

async function listen(active) {
  const content = await active.receive()
  received.value = content
  element("inbox").hidden = false
  element("copied").textContent = ""
}

const events = new Map()
let seq = 0
let sendSignal
let direct
let Checksum
let retryConnect
let probe
let lastJob

function log(message) {
  const event = { type: "event", time: new Date().toISOString(), seq: ++seq, message }
  events.set(event.seq, event)
  sendSignal?.(event)
}

function route(reason) {
  status.textContent = direct?.pipe ? "已连接 · 直连" : "已连接 · 中转"
  element("route").textContent = reason
}

function lock() {
  controls.disabled = sending || !session
  element("download").disabled = controls.disabled
  element("retry").disabled = controls.disabled
}

function wake() {
  retryConnect?.()
  if (!session) return
  clearTimeout(probe?.timer)
  const active = session
  const timer = setTimeout(() => {
    if (active !== session) return
    log("恢复后中转无响应，重新连接")
    active.close()
  }, 2500)
  probe = { seq: ++seq, timer }
  sendSignal?.({ type: "ping", seq })
  direct?.resume(sending)
}

document.addEventListener("visibilitychange", () => {
  log(document.hidden ? "页面隐藏" : "页面恢复显示")
  if (!document.hidden) wake()
})
window.addEventListener("online", wake)
window.addEventListener("pageshow", event => {
  if (event.persisted) wake()
})

async function signals(active) {
  const link = await active.open(true)
  if (session !== active) return
  let writes = Promise.resolve()
  sendSignal = data => {
    writes = writes.then(() => writeJSON(link, data)).catch(error => {
      if (active === session) {
        element("route").textContent = `信令发送失败：${error}`
        active.close()
      }
    })
  }
  for (const event of events.values()) sendSignal(event)
  const config = await readJSON(link)
  if (session !== active) return
  if (config.type !== "hello") throw new Error("缺少电脑配置")
  if (config.file) {
    const header = config.file
    element("filename").textContent = `${header.name} · ${header.size.toLocaleString()} 字节`
    element("download").onclick = () => run({ header, download: true })
    element("shared").hidden = false
  }
  direct = new Direct(sendSignal, log, route)
  direct.start(config)
  while (session === active) {
    const data = await readJSON(link)
    if (session !== active) return
    if (data.type === "ack") events.delete(data.seq)
    else if (data.type === "pong") {
      if (probe?.seq === data.seq) {
        clearTimeout(probe.timer)
        log("中转响应正常")
      }
    } else await direct.signal(data)
  }
}

async function main() {
  const login = credentials()
  const wasm = await import("./pkg/page.js")
  await wasm.default()
  Checksum = wasm.Checksum
  log(`浏览器 ${navigator.userAgent}`)
  for (;;) {
    let stage = "初始化连接"
    const report = value => {
      stage = value
      status.textContent = stage + "…"
    }
    try {
      const cancel = new Promise(resolve => { retryConnect = resolve })
      session = await wasm.connect(login.id, login.relay, login.key, report, cancel, login.token)
      retryConnect = null
    } catch (error) {
      retryConnect = null
      if (error === "重新拨号") {
        log("页面恢复，重新拨号")
        continue
      }
      if (error === "口令错误" || error === "口令已使用") {
        sessionStorage.removeItem(storageKey)
        status.textContent = error
        return
      }
      const failure = stage + (error === "超时" ? "超时" : "失败")
      console.warn(failure)
      log(`${failure}：${error}`)
      status.textContent = error === "超时" ? `${failure}，正在重试` : `${failure}，正在重试（${error}）`
      await new Promise(resolve => {
        const timer = setTimeout(resolve, 3000)
        retryConnect = () => { clearTimeout(timer); resolve() }
      })
      retryConnect = null
      continue
    }
    log(login.token ? "iroh 已连接" : "iroh 已重连")
    delete login.token
    route("正在建立信令")
    lock()
    const active = session
    listen(active).catch(error => {
      if (session === active) element("route").textContent = `接收失败（${error}）`
    })
    let reason
    try {
      reason = await Promise.race([active.closed(), signals(active)])
    } catch (error) {
      reason = `信令中断：${error}`
      active.close()
    }
    clearTimeout(probe?.timer)
    sendSignal = null
    log(`iroh 断开：${reason}`)
    direct?.close("连接中断")
    direct = null
    session = null
    lock()
    element("route").textContent = ""
    status.textContent = `正在重连（${reason}）`
  }
}

async function run(job) {
  if (!session || sending) return
  const active = session
  const routeAtStart = direct
  const pipe = !job.text && direct?.pipe
  const path = pipe ? "direct" : "relay"
  const via = pipe ? "直连" : "中转"
  const action = job.download ? "下载" : "发送"
  const { name, size } = job.header
  sending = true
  lock()
  element("retry").hidden = true
  lastJob = job
  progress.max = Math.max(1, size)
  progress.value = 0
  progress.hidden = false
  result.textContent = `${via}${action} ${name}`
  result.dataset.path = path
  delete result.dataset.sha256
  const start = performance.now()
  let link
  try {
    if (pipe) await pipe.check
    link = pipe || await active.open(false)
    const digest = await transfer(link, job, Checksum, bytes => {
      progress.value = bytes
      result.textContent = bytes === size ? "正在核对摘要…" : `${via}${action} · ${Math.floor(100 * bytes / size)}%`
    })
    progress.value = progress.max
    result.textContent = `已${action} ${name} · ${via} · ${speed(size, performance.now() - start)}`
    result.dataset.sha256 = digest
    lastJob = null
  } catch (error) {
    const reason = `${via}${action}失败：${error}`
    log(reason)
    result.textContent = reason
    element("retry").hidden = false
    if (pipe && routeAtStart.pipe === pipe) routeAtStart.fail(routeAtStart.id, reason)
  } finally {
    if (!pipe) link?.free()
    sending = false
    lock()
  }
}

function upload(blob, name, text = false) {
  run({ blob, text, header: { name, size: blob.size, mime: blob.type || "application/octet-stream" } })
}

element("choose").onclick = () => file.click()
file.onchange = () => {
  const selected = file.files[0]
  if (selected) upload(selected, selected.name)
  file.value = ""
}
text.oninput = () => { element("send").disabled = !text.value }
element("send").onclick = () => upload(new Blob([text.value], { type: "text/plain" }), "文字.txt", true)
element("retry").onclick = () => run(lastJob)
element("test").onclick = () => {
  const size = (direct?.pipe ? 20 : 2) * 1048576
  run({ header: { name: "测速.bin", mime: "application/octet-stream", size } })
}
element("copy").onclick = async () => {
  const feedback = element("copied")
  try {
    if (window.isSecureContext && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(received.value)
    } else {
      received.focus()
      received.select()
      received.setSelectionRange(0, received.value.length)
      if (!document.execCommand("copy")) throw new Error("浏览器拒绝复制")
    }
    feedback.textContent = "已复制"
  } catch (error) {
    feedback.textContent = `复制失败，请长按文字复制（${error.message}）`
  }
}

main().catch(error => { status.textContent = `无法连接（${error}）` })
