local source = vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h')
local root = vim.env.MYR_NVIM_RUNTIME or source
vim.opt.runtimepath:prepend(root)
vim.cmd('filetype on')
vim.cmd('syntax enable')
require('myr').setup({ cmd = { vim.fn.fnamemodify(arg[1], ':p') } })
local path = vim.fn.tempname() .. '.myr'
vim.fn.writefile({ 'pane records {' }, path)
vim.cmd('edit ' .. vim.fn.fnameescape(path))
assert(vim.bo.filetype == 'myr')
local initial = vim.api.nvim_get_current_buf()
assert(vim.wait(5000, function()
  return #vim.diagnostic.get(0, { severity = vim.diagnostic.severity.ERROR }) > 0
end, 20), 'Myr LSP did not publish an error')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "pane records {title:'Records'}", 'screen Main [records]' })
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), 'Diagnostics did not clear after repair')
local client = assert(vim.lsp.get_clients({ bufnr = 0, name = 'myr' })[1])
local result = assert(client:request_sync('textDocument/documentSymbol', { textDocument = { uri = vim.uri_from_bufnr(0) } }, 2000, 0))
assert(#result.result == 2)
vim.api.nvim_buf_set_lines(0, -1, -1, false, { 'screen main [records]' })
assert(vim.wait(5000, function()
  return #vim.diagnostic.get(0, { severity = vim.diagnostic.severity.WARN }) == 1
end, 20), 'Myr LSP did not publish the case warning')
local warning = vim.diagnostic.get(0, { severity = vim.diagnostic.severity.WARN })[1]
assert(warning.message:find('use "Main"', 1, true))
assert(warning.user_data.lsp.relatedInformation[1].location.range.start.line == 1)
vim.api.nvim_buf_set_lines(0, 2, 3, false, {})
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), 'Case warning did not clear')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  "pane records {title:'Records'}",
  'screen Main [records records empty] cols < 80 [records]',
})
local document = {uri = vim.uri_from_bufnr(0)}
local params = {textDocument = document, position = {line = 1, character = 14},
  context = {includeDeclaration = true}}
assert(vim.wait(5000, function()
  local reply = client:request_sync('textDocument/references', params, 1000, 0)
  return reply and reply.result and #reply.result == 4
end, 20), 'References did not include the span and responsive variant')
local definition = assert(client:request_sync('textDocument/definition', params, 2000, 0))
assert(definition.result.range.start.line == 0)
local edits = assert(client:request_sync('textDocument/formatting', {
  textDocument = document, options = {tabSize = 2, insertSpaces = true},
}, 2000, 0)).result
assert(#edits > 0)
vim.lsp.util.apply_text_edits(edits, vim.api.nvim_get_current_buf(), 'utf-16')
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), 'Formatted grid diagnostics did not clear')
client:stop()
assert(vim.wait(5000, function() return #vim.lsp.get_clients({ name = 'myr' }) == 0 end, 20), 'LSP did not stop')

vim.lsp.enable('myr', false)
local buf = vim.api.nvim_create_buf(true, false)
vim.api.nvim_set_current_buf(buf)
vim.api.nvim_buf_set_name(buf, vim.fn.tempname() .. '.myr')
vim.bo[buf].filetype = 'myr'
document = { uri = vim.uri_from_bufnr(buf) }
local server = vim.fn.fnamemodify(arg[1], ':p')
local catalog = source .. '/../../crates/myr-lsp/tests/fixtures/completion.catalog.json'
vim.api.nvim_buf_set_lines(buf, 0, -1, false, { '' })
local received
local id = assert(vim.lsp.start({
  handlers = {
    ['textDocument/publishDiagnostics'] = function(_, response)
      if response.uri == document.uri then received = response.version end
    end,
  },
  name = 'myr-completion',
  cmd = { server, '--stdio', '--catalog', catalog },
  root_dir = vim.fn.fnamemodify(path, ':h'),
  flags = { debounce_text_changes = 0 },
}))
local completion = assert(vim.lsp.get_client_by_id(id))
assert(vim.wait(5000, function() return completion.initialized and received ~= nil end, 20), 'Catalog client did not start')
assert(completion.offset_encoding == 'utf-16')

local function request(method, position)
  local tick = vim.api.nvim_buf_get_changedtick(buf)
  assert(vim.wait(3000, function() return received == tick end, 10),
    ('Waiting for document version %d, got %s'):format(tick, received))
  local reply = assert(completion:request_sync(method, {
    textDocument = document, position = position,
  }, 2000, buf))
  assert(not reply.err, vim.inspect(reply.err))
  return reply.result
end

local function candidates(draft, column)
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, { draft })
  return request('textDocument/completion', { line = 0, character = column })
end

local function apply(marked, label, expected, finish)
  local before, after = marked:match('^(.-)|(.*)$')
  local items = candidates(before .. after, vim.str_utfindex(before, 'utf-16'))
  local matches = vim.tbl_filter(function(item) return item.label == label end, items)
  assert(#matches == 1, marked .. ': ' .. vim.inspect(items))
  local edit = assert(matches[1].textEdit)
  vim.lsp.util.apply_text_edits({ edit }, buf, completion.offset_encoding)
  local actual = table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), '\n')
  assert(actual == expected, marked .. ' became ' .. actual)
  if finish then
    vim.api.nvim_buf_set_text(buf, 0, #actual, 0, #actual, { finish })
  end
  local symbols = request('textDocument/documentSymbol')
  local full = expected .. (finish or '')
  assert(#symbols == 1 and symbols[1].range['end'].character == vim.str_utfindex(full, 'utf-16'),
    'Edited declaration did not parse: ' .. full)
end

apply('pane profile {wr|', 'wrap', 'pane profile {"wrap"', ':true}')
apply('screen home {panes:{profile:{wr|', 'wrap', 'screen home {panes:{profile:{"wrap"', ':false}}}')
apply('pane profile {custom:[0x2,true,], foc|us:false}', 'focusable',
  'pane profile {custom:[0x2,true,], focusable:false}')
apply([[screen home {panes:{'pro\u0066ile':{style:{'line.m|ode':'compact'}}}}]], 'line.mode',
  [[screen home {panes:{'pro\u0066ile':{style:{"line.mode":'compact'}}}}]])
apply([[pane profile {style:{"line.mode":'a\'|old'}}]], [[a"b\c]],
  [[pane profile {style:{"line.mode":"a\"b\\c"}}]])
apply([[app {navigationKeys:'esc|]], 'escapeEnter', 'app {navigationKeys:"escapeEnter"', '}')
apply([[app {tag:'😀', navigationKeys:'sh|iftHjkl', extra:1}]], 'shiftHjkl',
  [[app {tag:'😀', navigationKeys:"shiftHjkl", extra:1}]])
apply([[app {navigationKeys:"sh|}]], 'shiftHjkl', 'app {navigationKeys:"shiftHjkl"}')
apply([[app {navigationKeys:'sh| /* keep */, custom:true}]], 'shiftHjkl',
  'app {navigationKeys:"shiftHjkl" /* keep */, custom:true}')
for _, draft in ipairs({ 'pane profile { // wr', 'pane profile { /* wr', 'pane profile {custom:{wr' }) do
  assert(#candidates(draft, #draft) == 0, draft)
end
assert(#candidates("app {navigationKeys:'😀'}", 22) == 0)
assert(#candidates("app {navigationKeys:'😀'}", 26) == 0)
completion:stop()
assert(vim.wait(5000, function() return not vim.lsp.get_client_by_id(id) end, 20), 'Catalog client did not stop')
vim.api.nvim_buf_delete(initial, { force = true })
vim.api.nvim_buf_delete(buf, { force = true })
vim.fn.delete(path)
print('Neovim LSP: attached, diagnosed, repaired, navigated, applied completions, and stopped')
dofile(source .. '/tests/catalogs.lua')
vim.cmd('qa!')
