/** 拍卖台。展示本次委托的公开拍品，仅按当前席位获准的动作与金额范围接受报价。 */
const lots = document.querySelector('#lots')
const controls = document.querySelector('#offers')
const amount = document.querySelector('#amount')
const submitButton = document.querySelector('#submit')
const passButton = document.querySelector('#pass')
const result = document.querySelector('#result')
const sheet = new Image()
const methods = ['公开竞价', '优先承购', '秘密竞标', '一口价', '联合拍卖']
let offers = []
let phaseSeq = 0
let scope = ''
let pending = ''
let requestNumber = 0
let lotKey = ''

// 图集保留原存档的印刷格位：4700 系列占前六行，4800 系列从第七行开始，每行十格。
function paint(canvas) {
  const source = Number(canvas.dataset.artwork)
  const index = (Math.floor(source / 100) - 47) * 60 + source % 100
  const x = (index % 10) * canvas.width
  const y = Math.floor(index / 10) * canvas.height
  if (sheet.naturalWidth && x >= 0 && y >= 0 && y + canvas.height <= sheet.naturalHeight) {
    canvas.getContext('2d').drawImage(sheet, x, y, canvas.width, canvas.height, 0, 0, canvas.width, canvas.height)
  }
}
sheet.addEventListener('load', () => lots.querySelectorAll('canvas').forEach(paint))
sheet.src = 'lots.webp'

function lotCard(item, families) {
  const card = document.createElement('article')
  const image = document.createElement('canvas')
  image.width = 160
  image.height = 247
  image.dataset.artwork = String(item.artwork)
  image.setAttribute('aria-hidden', 'true')
  paint(image)
  const name = document.createElement('h2')
  name.textContent = item.name
  const detail = document.createElement('p')
  detail.textContent = [families[item.family], item.crowns + ' 冠', methods[item.method], item.stolen ? '失窃品' : ''].filter(Boolean).join(' · ')
  const copy = document.createElement('div')
  copy.append(name, detail)
  card.append(image, copy)
  return card
}

function update(view, readOnly) {
  const state = view.public_state
  const key = JSON.stringify(state.lot ?? [])
  if (key !== lotKey) {
    lotKey = key
    lots.replaceChildren(...(state.lot ?? []).map(item => lotCard(item, state.family_order)))
  }
  const seller = view.players.find(seat => seat.actor_id === state.seller)
  document.querySelector('#round').textContent = '第 ' + view.round_num + ' 轮'
  document.querySelector('#quote').textContent = (seller ? seller.display_name + ' 主持 · ' : '') + state.summary
  offers = readOnly ? [] : view.allowed_actions.filter(action =>
    ['raise', 'set_price', 'seal', 'buy', 'pass'].includes(action.action_type))
  phaseSeq = view.phase_seq
  const nextScope = JSON.stringify([view.room_id, view.viewer_id, phaseSeq, view.phase, key, offers.map(a => a.action_type)])
  if (nextScope !== scope) {
    scope = nextScope
    pending = ''
    amount.value = ''
    result.textContent = ''
  }
  const primary = offers.find(a => a.action_type !== 'pass')
  const pass = offers.find(a => a.action_type === 'pass')
  const bounds = primary?.payload_schema.properties?.amount
  controls.hidden = offers.length === 0
  document.querySelector('#amount-field').hidden = !bounds
  amount.disabled = !bounds || Boolean(pending)
  if (bounds) {
    amount.min = String(bounds.minimum)
    amount.max = String(bounds.maximum)
    amount.placeholder = amount.min + '–' + amount.max
    document.querySelector('#amount-label').textContent = primary.label
  }
  submitButton.hidden = !primary
  submitButton.disabled = !primary || Boolean(pending)
  submitButton.textContent = bounds ? '确认' + primary.label.replace('（万）', '') : primary?.label || ''
  passButton.hidden = !pass
  passButton.disabled = !pass || Boolean(pending)
  passButton.textContent = pass?.label || ''
}

function submit(offer) {
  if (!offer || pending) return
  const payload = {}
  if (offer.payload_schema.properties?.amount) {
    if (!amount.reportValidity() || !Number.isSafeInteger(amount.valueAsNumber)) return
    payload.amount = amount.valueAsNumber
  }
  pending = offer.action_type + '-' + (++requestNumber)
  submitButton.disabled = true
  passButton.disabled = true
  amount.disabled = true
  result.textContent = '正在提交…'
  parent.postMessage({ type: 'action_submit', request_id: pending, action_type: offer.action_type,
    payload, expected_phase_seq: phaseSeq }, '*')
}

// 宿主的沙盒只允许脚本。点击和回车都通过动作消息提交报价。
submitButton.addEventListener('click', () => submit(offers.find(a => a.action_type !== 'pass')))
amount.addEventListener('keydown', event => {
  if (event.key === 'Enter' && !event.isComposing) {
    event.preventDefault()
    submitButton.click()
  }
})
passButton.addEventListener('click', () => submit(offers.find(a => a.action_type === 'pass')))
mountPanel(update, message => {
  if (!pending || message.request_id !== pending) return
  if (message.ok) {
    result.textContent = '已提交，等待牌桌更新。'
    return
  }
  pending = ''
  result.textContent = message.error || '提交失败，请重试。'
  submitButton.disabled = submitButton.hidden
  passButton.disabled = passButton.hidden
  amount.disabled = document.querySelector('#amount-field').hidden
})
