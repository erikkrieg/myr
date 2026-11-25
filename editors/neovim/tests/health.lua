local source = vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h')
local root = vim.env.MYR_NVIM_RUNTIME or source
vim.opt.runtimepath:prepend(root)
vim.cmd('filetype plugin on')
vim.cmd('new test.myr')
assert(vim.bo.shiftwidth == 2 and vim.bo.softtabstop == 2 and vim.bo.expandtab)
assert(vim.bo.commentstring == '// %s')
vim.cmd('setfiletype text')
vim.cmd('setlocal filetype=text')
assert(vim.bo.shiftwidth == vim.go.shiftwidth)
vim.cmd('enew')
vim.bo.shiftwidth = 6
vim.bo.commentstring = '# %s'
vim.cmd('setfiletype myr')
assert(vim.bo.shiftwidth == 6 and vim.bo.commentstring == '# %s')
local reports = {}
for _, level in ipairs({ 'start', 'ok', 'info', 'warn', 'error' }) do
  vim.health[level] = function(message) table.insert(reports, {level, message}) end
end
vim.lsp.config('myr', { cmd = { '/nonexistent/myr-lsp' } })
require('myr.health').check()
assert(vim.iter(reports):any(function(r) return r[1] == 'error' and r[2]:find('not found', 1, true) end))
reports = {}
vim.lsp.config('myr', { cmd = { vim.fn.fnamemodify(arg[1], ':p') } })
require('myr.health').check()
assert(not vim.iter(reports):any(function(r) return r[1] == 'error' end))
assert(vim.iter(reports):any(function(r) return r[2]:match('^myr%-lsp') end))
local docs = vim.fn.tempname()
vim.fn.mkdir(docs, 'p')
vim.fn.writefile(vim.fn.readfile(root .. '/doc/myr.txt'), docs .. '/myr.txt')
vim.cmd('helptags ' .. vim.fn.fnameescape(docs))
assert(table.concat(vim.fn.readfile(docs .. '/tags'), '\n'):find('myr%-health'))
vim.fn.delete(docs, 'rf')
print('Neovim health, help tags, defaults and explicit overrides passed')
vim.cmd('qa!')
