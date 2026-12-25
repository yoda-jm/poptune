ardour {
	["type"]    = "EditorAction",
	name        = "Edit in PopTune",
	license     = "AGPL-3.0-or-later",
	author      = "PopTune",
	description = [[Open the selected region in the PopTune note editor. "Bring back from PopTune" then puts the corrected sound in its place.]]
}

function factory () return function ()
	local DIR
@COMMON@
	local list = selected ()
	if #list ~= 1 then
		say ("Select one region of a mono track first.")
		return
	end
	local r = list[1]
	local project, _, file = project_of (r)

	if not project then
		-- a new project: the sound of the region as recorded, without its gain, fades and effects
		local base = r:name ():gsub ("%.%w+$", ""):gsub ("[^%w _\128-\255-]", " "):gsub ("^[ _-]+", "")
		if base == "" then base = "region" end
		project = base
		local n = 2
		while exists (DIR .. "/" .. project .. ".poptune/source.wav") do
			project = base .. " " .. n
			n = n + 1
		end
		local dir = DIR .. "/" .. project .. ".poptune"
		os.execute ("mkdir -p " .. quote (dir))
		local wav = io.open (dir .. "/source.wav", "wb")
		if not wav then
			say ("Cannot write in " .. dir)
			return
		end
		local rate, len = math.floor (Session:nominal_sample_rate ()), r:length ():samples ()
		wav:write ("RIFF", string.pack ("<I4", 36 + 4 * len), "WAVEfmt ", string.pack ("<I4I2I2I4I4I2I2", 16, 3, 1, rate, 4 * rate, 4, 32), "data", string.pack ("<I4", 4 * len))
		local block = 4096
		local shm = ARDOUR.DSP.DspShm (block)
		local mem = shm:to_float (0)
		local sound = r:to_audioregion ():to_readable ()
		local form = "<" .. ("f"):rep (block)
		local at = 0
		while at < len do
			local n = sound:read (mem, at, math.min (block, len - at), 0)
			if n <= 0 then break end
			wav:write (string.pack (n == block and form or "<" .. ("f"):rep (n), table.unpack (mem:get_table (n))))
			at = at + n
		end
		wav:close ()
		if at < len then
			os.remove (dir .. "/source.wav")
			say ("The sound of this region could not be read to its end.")
			return
		end
		cover (file, r:start ():samples (), len, project)
	end
	-- the notes are found in the background; the page opens when they are
	os.forkexec ("/usr/bin/env", "-u", "LD_LIBRARY_PATH", "-u", "GTK_PATH", "@NODE@", ROOT .. "/plugin/ardour/open.mjs", DIR, project)
end end
