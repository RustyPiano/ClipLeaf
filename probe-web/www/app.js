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

async function main() {
  const login = credentials()
  const { default: init, connect } = await import("./pkg/page.js")
  await init()
  for (;;) {
    let stage = "初始化连接"
    const report = value => {
      stage = value
      status.textContent = stage + "…"
    }
    try {
      session = await connect(login.id, login.relay, login.key, report, login.token)
    } catch (error) {
      if (error === "口令错误" || error === "口令已使用") {
        sessionStorage.removeItem(storageKey)
        status.textContent = error
        return
      }
      const failure = stage + (error === "超时" ? "超时" : "失败")
      console.warn(failure)
      status.textContent = error === "超时" ? `${failure}，正在重试` : `${failure}，正在重试（${error}）`
      await new Promise(resolve => setTimeout(resolve, 3000))
      continue
    }
    delete login.token
    status.textContent = "已连接"
    controls.disabled = sending
    const active = session
    listen(active).catch(error => {
      if (session === active) status.textContent = `接收失败（${error}）`
    })
    const reason = await active.closed()
    session = null
    controls.disabled = true
    status.textContent = `正在重连（${reason}）`
  }
}

async function send(blob, name) {
  if (!session || sending) return
  sending = true
  controls.disabled = true
  progress.max = Math.max(1, blob.size)
  progress.value = 0
  progress.hidden = false
  result.textContent = `正在发送 ${name}`
  delete result.dataset.sha256
  try {
    const digest = await session.send(blob, name, blob.type || "application/octet-stream", bytes => {
      progress.value = bytes
      result.textContent = bytes === blob.size
        ? "等待电脑确认…"
        : `${name} · ${Math.floor(100 * bytes / blob.size)}%`
    })
    progress.value = progress.max
    result.dataset.sha256 = digest
    result.textContent = `已发送 ${name}`
  } catch (error) {
    result.textContent = `发送失败（${error}）`
  } finally {
    sending = false
    controls.disabled = !session
  }
}

element("choose").onclick = () => file.click()
file.onchange = () => {
  const selected = file.files[0]
  if (selected) send(selected, selected.name)
  file.value = ""
}
text.oninput = () => { element("send").disabled = !text.value }
element("send").onclick = () => send(new Blob([text.value], { type: "text/plain" }), "文字.txt")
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
