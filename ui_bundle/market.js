/** 行情牌。按版图顺序呈现公开件数、累计单价和封盘记录，展开状态由本面板保留。 */
const market = document.querySelector('#market')
const historyHead = document.querySelector('#history-head')
const historyBody = document.querySelector('#history-body')
let signature = ''

function cell(tag, value, scope) {
  const node = document.createElement(tag)
  node.textContent = String(value)
  if (scope) node.scope = scope
  return node
}

function familyCell(name, index) {
  const node = cell('th', name, 'row')
  node.dataset.family = String(index)
  return node
}

function settlement(view, readOnly) {
  const state = view.public_state
  const closed = ['round_end', 'finished'].includes(view.phase)
  const closing = document.querySelector('#closing')
  closing.hidden = !closed
  closing.textContent = closed ? (state.lot?.length ? '触发封盘的拍品未成交。' : '') +
    '仅本轮上榜品类按累计价兑现，失窃品抵扣，最低余 0 万。' : ''
  const account = document.querySelector('#account')
  const balance = document.querySelector('#balance')
  const mine = view.private_state
  const key = JSON.stringify([view.room_id,view.viewer_id,view.round_num,view.phase,readOnly])
  if (account.dataset.scope !== key) account.open = false
  account.dataset.scope = key
  balance.replaceChildren()
  account.hidden = true
  if (closed && !readOnly && Number.isInteger(mine?.before_close)) {
    const myGallery = state.gallery.find(seat => seat.actor_id === view.viewer_id)
    const awarded = state.awards.at(-1)
    if (myGallery && awarded) {
      account.hidden = false
      myGallery.net_crowns.forEach((crowns,i) => {
        if (!crowns) return
        const rate = awarded[i] ? state.cumulative_prices[i] : 0
        balance.append(cell('p', state.family_order[i] + ' · ' + crowns + ' 冠 × ' + rate + ' = ' + crowns * rate + ' 万'))
      })
      const change = mine.cash - mine.before_close
      balance.append(cell('strong', mine.before_close + ' → ' + mine.cash + ' 万，实收净额 ' + (change > 0 ? '+' : '') + change + ' 万'))
    }
  }
  const ranking = document.querySelector('#ranking')
  ranking.hidden = !state.final_cash
  const list = ranking.querySelector('ol')
  list.replaceChildren()
  if (state.final_cash) {
    const rows = state.final_cash.map((cash,i) => ({cash, name: view.players[i].display_name}))
    rows.sort((a,b) => b.cash - a.cash)
    rows.forEach(row => list.append(cell('li', row.name + ' · ' + row.cash + ' 万' + (row.cash === rows[0].cash ? ' · 获胜' : ''))))
  }
}

mountPanel((view, readOnly) => {
  settlement(view, readOnly)
  const state = view.public_state
  document.querySelector('#round').textContent = '第 ' + view.round_num + ' 轮'
  const key = JSON.stringify([state.family_order, state.counts, state.cumulative_prices, state.awards])
  if (signature === key) return
  signature = key
  market.replaceChildren()
  historyBody.replaceChildren()
  historyHead.replaceChildren(cell('th', '万／冠', 'col'),
    ...state.awards.map((_, i) => cell('th', '第 ' + (i + 1) + ' 轮', 'col')))
  state.family_order.forEach((name, index) => {
    const row = market.insertRow()
    row.append(familyCell(name, index), cell('td', state.counts[index]), cell('td', state.cumulative_prices[index]))
    const history = historyBody.insertRow()
    history.append(familyCell(name, index), ...state.awards.map(prices => cell('td', prices[index])))
  })
  document.querySelector('#history').hidden = state.awards.length === 0
  document.querySelector('#empty').hidden = state.awards.length !== 0
})
