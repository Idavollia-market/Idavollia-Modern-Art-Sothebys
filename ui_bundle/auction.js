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
const bidDraft = window.connectDraft((state, message) => {
  if (state.payload?.amount != null) amount.value = String(state.payload.amount)
  else if (!state.action_type) amount.value = ''
  passButton.setAttribute('aria-pressed', String(state.action_type === 'pass'))
  submitButton.setAttribute('aria-pressed', String(!!state.action_type && state.action_type !== 'pass'))
  submitButton.disabled = state.busy || submitButton.hidden
  passButton.disabled = state.busy || passButton.hidden
  amount.disabled = state.busy || document.querySelector('#amount-field').hidden
  result.textContent = message
  previewPayment()
})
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

let currentView
function previewPayment() {
  const payment = document.querySelector('#payment')
  payment.textContent = ''
  if (!currentView) return
  const {private_state: mine, public_state: state, phase, viewer_id: me} = currentView
  if (phase === 'sealed' && mine?.sealed_bid != null) {
    payment.textContent = '本席已交密标，等待开标。金额可在私密底牌中核对。'
    return
  }
  const action = offers.find(o => o.action_type !== 'pass')
  if (!action || !Number.isInteger(mine?.cash)) return
  const price = action.action_type === 'buy' ? state.price : amount.valueAsNumber
  if (!Number.isInteger(price) || (action.action_type !== 'buy' && !amount.validity.valid)) return
  const stolen = state.lot?.some(card => card.stolen)
  const bank = phase === 'sealed' && (stolen || state.mode !== 'book')
  const rule = stolen ? '落标付款，得标退回' : bank ? '无论是否得标均付款' :
    phase === 'price' ? '无人承购时自购' : '得标时付款'
  let info = rule + ' · 支付后余 ' + (mine.cash - price) + ' 万'
  if (!bank && state.original_seller !== state.seller && price > 0) {
    const share = Math.floor(price / 2)
    const recipient = id => id === me ? '银行' : currentView.players.find(p => p.actor_id === id)?.display_name
    info += ' · ' + recipient(state.original_seller) + '收 ' + share + ' 万，' + recipient(state.seller) + '收 ' + (price - share) + ' 万'
  }
  payment.textContent = info
}
amount.addEventListener('input', previewPayment)

function update(view, readOnly) {
  currentView = readOnly ? undefined : view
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
    amount.value = ''
    result.textContent = ''
  }
  const primary = offers.find(a => a.action_type !== 'pass')
  const pass = offers.find(a => a.action_type === 'pass')
  const bounds = primary?.payload_schema.properties?.amount
  controls.hidden = offers.length === 0
  document.querySelector('#amount-field').hidden = !bounds
  amount.disabled = !bounds || bidDraft.busy
  if (bounds) {
    amount.min = String(bounds.minimum)
    amount.max = String(bounds.maximum)
    amount.placeholder = amount.min + '–' + amount.max
    document.querySelector('#amount-label').textContent = primary.label
  } else {
    // 报价上限可能反映本席余额，切席时连同输入提示一起清空。
    amount.value = ''
    for (const attr of ['min', 'max', 'placeholder']) amount.removeAttribute(attr)
    document.querySelector('#amount-label').textContent = ''
  }
  submitButton.hidden = !primary
  submitButton.disabled = !primary || bidDraft.busy
  submitButton.textContent = bounds ? '预填' + primary.label.replace('（万）', '') : primary?.label || ''
  passButton.hidden = !pass
  passButton.disabled = !pass || bidDraft.busy
  passButton.textContent = pass?.label || ''
  previewPayment()
}

function submit(offer) {
  if (!offer || bidDraft.busy) return
  const payload = {}
  if (offer.payload_schema.properties?.amount) {
    if (!amount.reportValidity() || !Number.isSafeInteger(amount.valueAsNumber)) return
    payload.amount = amount.valueAsNumber
  }
  bidDraft.update(offer.action_type, payload)
}

// 宿主的沙盒只允许脚本。点击和回车都通过动作消息预填报价。
submitButton.addEventListener('click', () => submit(offers.find(a => a.action_type !== 'pass')))
amount.addEventListener('keydown', event => {
  if (event.key === 'Enter' && !event.isComposing) {
    event.preventDefault()
    submitButton.click()
  }
})
passButton.addEventListener('click', () => submit(offers.find(a => a.action_type === 'pass')))
mountPanel(update)
