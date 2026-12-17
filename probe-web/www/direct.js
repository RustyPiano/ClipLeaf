import { DirectPipe } from "./transfer.js"

async function selected(pc) {
  const stats = await pc.getStats()
  const entries = Array.from(stats.values())
  const transport = entries.find(item => item.type === "transport" && item.selectedCandidatePairId)
  const pair = transport ? stats.get(transport.selectedCandidatePairId) :
    entries.find(item => item.type === "candidate-pair" && item.state === "succeeded" && (item.nominated || item.selected))
  if (!pair) throw new Error("未找到选中的 ICE 线路")
  const local = stats.get(pair.localCandidateId)
  const remote = stats.get(pair.remoteCandidateId)
  if (!local || !remote) throw new Error("浏览器未提供候选信息")
  return `手机选中 ${local.candidateType} → ${remote.candidateType}`
}

export class Direct {
  constructor(send, log, show) {
    this.send = send
    this.log = log
    this.show = show
    this.delay = 1000
    this.id = 0
  }

  start(config) {
    let reason
    if (new URLSearchParams(location.search).has("relay")) reason = "网址指定中转"
    else if (!config.direct) reason = "电脑已关闭直连"
    else if (typeof RTCPeerConnection !== "function") reason = "浏览器没有 RTCPeerConnection"
    if (reason) {
      this.log(`${reason}，使用中转`)
      this.show(reason)
      return
    }
    this.stun = config.stun
    this.attempt()
  }

  async attempt() {
    const id = ++this.id
    this.show("正在尝试直连")
    this.timer = setTimeout(() => this.fail(id, "直连超时（15 秒）"), 15000)
    try {
      const pc = new RTCPeerConnection({ iceServers: [{ urls: this.stun }] })
      this.pc = pc
      const channel = pc.createDataChannel("clipleaf", { ordered: true })
      this.pending = []
      const candidates = []
      let offered = false
      pc.onicecandidate = ({ candidate }) => {
        if (id !== this.id || !candidate?.candidate) return
        const data = { type: "candidate", id, candidate: candidate.toJSON() }
        if (offered) this.send(data)
        else candidates.push(data)
      }
      pc.onicecandidateerror = event => {
        if (id === this.id) this.log(`手机 STUN 失败 ${event.url} ${event.errorCode} ${event.errorText}`)
      }
      pc.oniceconnectionstatechange = () => this.state(id, "ICE", pc.iceConnectionState)
      pc.onicegatheringstatechange = () => this.state(id, "ICE 收集", pc.iceGatheringState)
      pc.onconnectionstatechange = () => this.state(id, "WebRTC", pc.connectionState)
      channel.onclose = () => this.fail(id, "直连通道关闭")
      channel.onerror = event => this.fail(id, event.error?.message || "直连通道错误")
      channel.onopen = () => {
        if (id !== this.id) return
        clearTimeout(this.timer)
        this.pipe = new DirectPipe(channel, pc.sctp?.maxMessageSize)
        this.stable = setTimeout(() => { this.delay = 1000 }, 30000)
        this.show("")
        this.log("直连已打开")
        selected(pc).then(this.log, error => this.log(`读取线路失败：${error}`))
      }
      const offer = await pc.createOffer()
      await pc.setLocalDescription(offer)
      if (id !== this.id) return
      this.send({ type: "offer", id, description: offer })
      offered = true
      for (const data of candidates) this.send(data)
    } catch (error) {
      this.fail(id, `创建直连失败：${error}`)
    }
  }

  state(id, label, state) {
    if (id !== this.id) return
    this.log(`${label} ${state}`)
    if (["failed", "closed", "disconnected"].includes(state)) this.fail(id, `${label} ${state}`)
  }

  async signal(data) {
    if (this.id !== data.id || !this.pc) return
    const pc = this.pc
    try {
      if (data.type === "failed") this.fail(data.id, data.reason)
      else if (data.type === "answer") {
        await pc.setRemoteDescription(data.description)
        if (pc !== this.pc) return
        for (const candidate of this.pending) await pc.addIceCandidate(candidate)
        this.pending = []
      } else if (data.type === "candidate") {
        if (pc.remoteDescription) await pc.addIceCandidate(data.candidate)
        else this.pending.push(data.candidate)
      } else throw new Error("未知直连信令")
    } catch (error) {
      this.fail(data.id, `处理直连信令失败：${error}`)
    }
  }

  fail(id, reason) {
    if (id !== this.id) return
    this.close(reason)
    this.send({ type: "stop", id })
    const message = `${reason}，使用中转，${this.delay / 1000} 秒后重试`
    this.log(message)
    this.show(message)
    this.retry = setTimeout(() => this.attempt(), this.delay)
    this.delay = Math.min(30000, this.delay * 2)
  }

  resume(busy) {
    if (!this.stun) return
    if (!this.pc) {
      clearTimeout(this.retry)
      this.attempt()
    } else {
      this.state(this.id, "ICE", this.pc.iceConnectionState)
      if (this.pc) this.state(this.id, "WebRTC", this.pc.connectionState)
      const pipe = this.pipe
      if (pipe && !busy && !pipe.check) {
        const id = this.id
        const timer = setTimeout(() => this.fail(id, "恢复后直连无响应"), 2500)
        pipe.check = pipe.write(Uint8Array.of(3))
          .then(() => pipe.read(1))
          .then(bytes => {
            if (bytes[0] !== 3) throw new Error("直连响应错误")
            this.log("直连响应正常")
          })
          .catch(error => this.fail(id, `直连检查失败：${error}`))
          .finally(() => {
            clearTimeout(timer)
            pipe.check = null
          })
      }
    }
  }

  close(reason) {
    ++this.id
    clearTimeout(this.timer)
    clearTimeout(this.stable)
    clearTimeout(this.retry)
    this.pipe?.interrupt(reason)
    this.pipe = null
    this.pc?.close()
    this.pc = null
  }
}
