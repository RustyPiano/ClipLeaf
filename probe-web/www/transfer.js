const encoder = new TextEncoder()
const decoder = new TextDecoder("utf-8", { fatal: true })
const maxChunk = 16384

function number(value) {
  const bytes = new Uint8Array(4)
  new DataView(bytes.buffer).setUint32(0, value)
  return bytes
}

export async function writeJSON(link, value, max = 65536) {
  const data = encoder.encode(JSON.stringify(value))
  if (data.length > max) throw new Error("消息过长")
  await link.write(number(data.length))
  await link.write(data)
}

export async function readJSON(link, max = 65536) {
  const bytes = await link.read(4)
  const size = new DataView(bytes.buffer, bytes.byteOffset).getUint32(0)
  if (!size || size > max) throw new Error("消息长度错误")
  return JSON.parse(decoder.decode(await link.read(size)))
}

export class DirectPipe {
  constructor(channel, limit) {
    this.channel = channel
    this.chunk = limit > 0 ? Math.min(limit, maxChunk) : maxChunk
    this.queue = []
    channel.binaryType = "arraybuffer"
    channel.bufferedAmountLowThreshold = 256 * 1024
    channel.onbufferedamountlow = () => this.drain?.resolve()
    channel.onmessage = event => {
      this.queue.push(new Uint8Array(event.data))
      this.pending?.resolve()
    }
  }

  interrupt(reason) {
    this.error = new Error(reason)
    this.pending?.reject(this.error)
    this.drain?.reject(this.error)
  }

  async wait(key, reason) {
    const timer = setTimeout(() => this.interrupt(reason), 30000)
    try {
      await new Promise((resolve, reject) => { this[key] = { resolve, reject } })
    } finally {
      clearTimeout(timer)
      this[key] = null
    }
  }

  async read(length) {
    if (this.error) throw this.error
    if (!this.queue.length) await this.wait("pending", "等待直连数据超时")
    const bytes = this.queue.shift()
    if (bytes.length !== length) throw new Error("直连数据块长度错误")
    return bytes
  }

  async write(bytes) {
    if (this.error) throw this.error
    if (bytes.length > this.chunk) throw new Error("超过直连消息上限")
    if (this.channel.bufferedAmount > 512 * 1024) {
      await this.wait("drain", "直连发送缓冲区等待超时")
    }
    if (this.channel.readyState !== "open") throw new Error("直连通道已关闭")
    this.channel.send(bytes)
  }
}

export function speed(bytes, ms) {
  return `${(ms / 1000).toFixed(2)} 秒 · ${(bytes / Math.max(ms, 1) * 1000 / 1048576).toFixed(2)} MiB/s`
}

export async function transfer(link, job, Checksum, progress) {
  const { header, blob, download } = job
  const chunk = link.chunk ?? maxChunk
  await link.write(Uint8Array.of(download ? 2 : 1))
  await link.write(number(chunk))
  if (download) {
    const remote = await readJSON(link, 4096)
    if (remote.name !== header.name || remote.size !== header.size || remote.mime !== header.mime) {
      throw new Error("下载文件信息已变化")
    }
  } else {
    await writeJSON(link, header, 4096)
  }
  const hash = new Checksum()
  const parts = []
  for (let offset = 0; offset < header.size; offset += chunk) {
    const end = Math.min(header.size, offset + chunk)
    let bytes
    if (download) {
      bytes = await link.read(end - offset)
      parts.push(bytes)
    } else {
      bytes = blob ? new Uint8Array(await blob.slice(offset, end).arrayBuffer()) : new Uint8Array(end - offset)
      if (bytes.length !== end - offset) throw new Error("文件读取不完整")
      await link.write(bytes)
    }
    hash.update(bytes)
    progress(end)
  }
  const digest = hash.finish()
  const receipt = decoder.decode(await link.read(64))
  if (receipt !== digest) throw new Error("SHA-256 不一致")
  await link.write(encoder.encode(digest))
  if ((await link.read(1))[0] !== 1) throw new Error("电脑未确认摘要")
  if (download) {
    const url = URL.createObjectURL(new Blob(parts, { type: header.mime }))
    const anchor = document.createElement("a")
    anchor.href = url
    anchor.download = header.name
    anchor.click()
    setTimeout(() => URL.revokeObjectURL(url), 60000)
  }
  return digest
}
