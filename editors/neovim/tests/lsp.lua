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
  'screen Main [work group work [records]]',
})
assert(vim.wait(5000, function()
  local reply = client:request_sync('textDocument/documentSymbol', {textDocument = {uri = vim.uri_from_bufnr(0)}}, 1000, 0)
  return reply and reply.result[2] and reply.result[2].children[1]
end, 20), 'Nested group symbol missing')
local document = {uri = vim.uri_from_bufnr(0)}
local position = {line = 1, character = 13}
local definition = assert(client:request_sync('textDocument/definition', {textDocument = document, position = position}, 2000, 0)).result
assert(definition.range.start.character == 24)
local references = assert(client:request_sync('textDocument/references', {
  textDocument = document, position = position, context = {includeDeclaration = true},
}, 2000, 0)).result
assert(#references == 2)
local edits = assert(client:request_sync('textDocument/formatting', {
  textDocument = document, options = {tabSize = 2, insertSpaces = true},
}, 2000, 0)).result
assert(#edits > 0)
vim.lsp.util.apply_text_edits(edits, vim.api.nvim_get_current_buf(), 'utf-16')
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), vim.inspect({lines=vim.api.nvim_buf_get_lines(0,0,-1,false),diagnostics=vim.diagnostic.get(0)}))
client:stop()
assert(vim.wait(5000, function() return #vim.lsp.get_clients({ name = 'myr' }) == 0 end, 20), 'LSP did not stop')
vim.fn.delete(path)
print('Neovim LSP: attached, diagnosed, repaired, navigated, and stopped')
vim.cmd('qa!')
