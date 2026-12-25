	local ROOT = "@ROOT@"
	local function quote (s) return "'" .. s:gsub ("'", "'\\''") .. "'" end
	local function exists (path)
		local f = io.open (path, "rb")
		if f then f:close () end
		return f ~= nil
	end
	local function say (text)
		LuaDialog.Message ("PopTune", text, LuaDialog.MessageType.Info, LuaDialog.ButtonType.Close):run ()
	end
	-- What a project covers: the file its sound comes from, and which samples of it.
	-- One line for the region first opened, one more for every corrected file brought back.
	local function covered ()
		local all = {}
		local f = io.open (DIR .. "/regions.tsv")
		if f then
			for l in f:lines () do
				local file, first, len, project = l:match ("^([^\t]*)\t(%d+)\t(%d+)\t(.*)$")
				if file then all[#all + 1] = { file = file, first = tonumber (first), len = tonumber (len), project = project } end
			end
			f:close ()
		end
		return all
	end
	local function cover (file, first, len, project)
		local f = assert (io.open (DIR .. "/regions.tsv", "a"))
		f:write (string.format ("%s\t%d\t%d\t%s\n", file, first, len, project))
		f:close ()
	end
	-- the project of a region and where the region starts in it; nil when it has none, or reaches outside of it
	local function project_of (r)
		local file, first, len = r:source (0):to_filesource ():path ():match ("[^/]*$"), r:start ():samples (), r:length ():samples ()
		local all = covered ()
		for i = #all, 1, -1 do
			local c = all[i]
			if c.file == file and first >= c.first and first + len <= c.first + c.len and exists (DIR .. "/" .. c.project .. ".poptune/source.wav") then
				return c.project, first - c.first
			end
		end
		return nil, 0, file
	end
	-- the selected regions PopTune can work on
	local function selected ()
		local list = {}
		for r in Editor:get_selection ().regions:regionlist ():iter () do
			local a = r:to_audioregion ()
			if not a:isnil () and a:n_channels () == 1 and not r:source (0):to_filesource ():isnil () then list[#list + 1] = r end
		end
		return list
	end

	if not os or not io or not os.forkexec then
		say ("Ardour keeps its scripts in a sandbox here: allow them in Preferences, Scripting.")
		return
	end
	DIR = Session:path ():gsub ("/$", "") .. "/poptune"
