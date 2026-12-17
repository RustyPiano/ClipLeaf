function log(host, result) {
  const suffix = host.endsWith(".") ? "带尾点" : "无尾点"
  console.log(`    ${host}（${suffix}） ${result}`)
}

export function category(message) {
  if (/^已连接 · (直连|中转)$/.test(message)) return "已连接"
  const phase = /^(?:初始化连接|连接中继|已连接中继，连接电脑|已连接电脑，验证口令)(?:失败|超时|…)/.exec(message)
  if (phase) return phase[0]
  if (["已连接", "口令错误", "口令已使用", "正在连接…"].includes(message)) return message
  if (/certificate|cert_|ssl|tls|secure connection/i.test(message)) return "TLS 或证书错误"
  if (/dns|resolve|name_not_resolved/i.test(message)) return "域名解析失败"
  if (/subprotocol|sec-websocket-protocol/i.test(message)) return "子协议错误"
  if (/CORS|access-control/i.test(message)) return "跨域限制"
  if (/timeout|timed out/i.test(message)) return "超时"
  if (/websocket/i.test(message)) return "WebSocket 错误"
  if (/wasm|webassembly/i.test(message)) return "WASM 错误"
  return "未分类"
}

export function observe(page) {
  let relay
  page.on("websocket", socket => {
    const host = new URL(socket.url()).hostname
    relay = host
    log(host, "创建 WebSocket")
    socket.once("framereceived", ({ payload }) =>
      log(host, Buffer.isBuffer(payload) ? "收到首帧（二进制）" : "收到首帧（文本）"))
    socket.once("framesent", () => log(host, "发出首帧"))
    socket.on("socketerror", message => log(host, `socketerror ${category(message)}`))
    socket.on("close", () => log(host, "WebSocket 关闭"))
  })
  page.on("requestfailed", request => {
    const host = new URL(request.url()).hostname
    log(host, `requestfailed ${category(request.failure()?.errorText)}`)
  })
  page.on("console", message => {
    const text = message.text()
    const address = text.match(/wss?:\/\/[^\s'"]+/i)?.[0]
    const host = URL.parse(address)?.hostname || relay ||
      URL.parse(message.location().url)?.hostname || new URL(page.url()).hostname
    log(host, `console ${message.type()} ${category(text)}`)
  })
  page.on("pageerror", error => log(new URL(page.url()).hostname, `网页异常 ${category(error.message)}`))
}

export async function compareSockets(page, relay) {
  const dial = new URL("relay", relay)
  dial.protocol = dial.protocol === "http:" || dial.protocol === "ws:" ? "ws:" : "wss:"
  const host = dial.hostname.replace(/\.$/, "")
  await Promise.all([host + ".", host].map(async hostname => {
    const url = new URL(dial)
    url.hostname = hostname
    const events = await page.evaluate(address => new Promise(resolve => {
      const protocols = ["iroh-relay-v3", "iroh-relay-v2", "iroh-relay-v1"]
      const start = performance.now()
      const events = []
      function record(result) {
        events.push(`${result} ${Math.round(performance.now() - start)} ms`)
      }
      let socket
      try {
        socket = new WebSocket(address, protocols)
      } catch (error) {
        record(`构造失败 ${error.name}`)
        resolve(events)
        return
      }
      const timer = setTimeout(() => {
        record("等待超时")
        socket.close()
      }, 12000)
      const limit = setTimeout(() => {
        record("未收到关闭码")
        resolve(events)
      }, 14000)
      socket.onopen = () => {
        socket.binaryType = "arraybuffer"
        const protocol = protocols.includes(socket.protocol) ? socket.protocol : "未协商预期子协议"
        record(`打开 ${protocol}`)
      }
      socket.onmessage = event => {
        record(event.data instanceof ArrayBuffer ? "收到 ArrayBuffer，主动关闭" : "首帧类型异常，主动关闭")
        socket.close(1000)
      }
      socket.onerror = () => record("错误")
      socket.onclose = event => {
        clearTimeout(timer)
        clearTimeout(limit)
        record(`关闭码 ${event.code}`)
        resolve(events)
      }
    }), url.href)
    log(hostname, `直接 WebSocket  ${events.join(" → ")}`)
  }))
}
