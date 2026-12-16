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

mountPanel(view => {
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
