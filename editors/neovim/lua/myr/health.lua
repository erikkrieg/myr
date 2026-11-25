local M = {}
function M.check()
  vim.health.start('Myr')
  if vim.fn.has('nvim-0.11') == 0 then
    vim.health.error('LSP setup requires Neovim 0.11+', { 'Upgrade Neovim, or use syntax highlighting without setup().' })
    return
  end
  vim.health.ok('Neovim supports the Myr LSP configuration')
  local runtime = vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h:h')
  vim.health.info('Runtime: ' .. runtime)
  local manifest = runtime .. '/SOURCE.json'
  if vim.fn.filereadable(manifest) == 1 then
    local ok, source = pcall(vim.json.decode, table.concat(vim.fn.readfile(manifest), '\n'))
    if ok and type(source) == 'table' and type(source.revision) == 'string' then
      vim.health.info('Source revision: ' .. source.revision)
    else
      vim.health.warn('Invalid SOURCE.json', { 'Reinstall the generated plugin distribution.' })
    end
  else
    vim.health.info('Development runtime; no distribution manifest')
  end
  local config = vim.lsp.config.myr or {}
  local command = config.cmd or { 'myr-lsp' }
  if type(command) ~= 'table' or type(command[1]) ~= 'string' then
    vim.health.warn('Server command is managed by a function; executable cannot be inspected')
  elseif vim.fn.executable(command[1]) ~= 1 then
    vim.health.error('Server executable not found: ' .. command[1], {
      'Install myr-lsp separately, or set require("myr").setup({cmd={"/path/to/myr-lsp"}}).',
      'Syntax highlighting works without the server. See :help myr-install.',
    })
  else
    vim.health.ok('Server executable: ' .. vim.fn.exepath(command[1]))
    local ok, result = pcall(function()
      return vim.system({ command[1], '--version' }, { text = true }):wait(1500)
    end)
    if ok and result.code == 0 and (result.stdout or ''):match('^myr%-lsp%s') then
      vim.health.info(vim.trim(result.stdout))
    else
      vim.health.warn('Could not read Myr server identity', { 'Check the configured executable. Wrapper commands may not support --version.' })
    end
  end
  local clients = vim.lsp.get_clients({ name = 'myr' })
  if #clients == 0 then
    vim.health.info('No Myr client is attached. Open a .myr file after enabling the LSP.')
  else
    for _, client in ipairs(clients) do
      vim.health.ok(('Client %d attached to %d buffer(s)'):format(client.id, vim.tbl_count(client.attached_buffers)))
    end
  end
end
return M
