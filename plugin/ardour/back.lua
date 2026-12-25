ardour {
	["type"]    = "EditorAction",
	name        = "Bring back from PopTune",
	license     = "AGPL-3.0-or-later",
	author      = "PopTune",
	description = [[Replace the selected regions with the sound corrected in PopTune, at the same place. One undo brings the originals back.]]
}

function factory () return function ()
	local DIR
@COMMON@
	-- Ardour runs with its own libraries: they are not for other programs
	local CLEAN = "env -u LD_LIBRARY_PATH -u GTK_PATH "
	local CLI = ROOT .. "/target/release/poptune"

	-- runs a command that must create `result`; says what went wrong
	local function run (cmd, result)
		local log = DIR .. "/last-error.txt"
		os.remove (log)
		os.execute (CLEAN .. cmd .. " 2>" .. quote (log))
		if exists (result) then
			os.remove (log)
			return true
		end
		local f = io.open (log)
		local why = f and f:read ("a") or ""
		if f then f:close () end
		say ("PopTune could not do it.\n" .. why)
		return false
	end
	local function track_of (r)
		for route in Session:get_tracks ():iter () do
			local t = route:to_track ()
			if not t:playlist ():region_by_id (r:to_stateful ():id ()):isnil () then return t end
		end
	end
	-- the corrected sound of a project in the session, as a whole-file region; imported once for all its regions
	local sounds = {}
	local function sound_of (project)
		if sounds[project] then return sounds[project] end
		if not exists (DIR .. "/" .. project .. ".poptune/project.json") then
			say ("PopTune is still finding the notes: try again when its page is open.")
			return
		end
		local n, wav = 0, nil
		local used = {}
		for _, c in ipairs (covered ()) do used[c.project .. "\t" .. c.file] = true end
		local before = {}
		for id, _ in ARDOUR.RegionFactory.regions ():iter () do before[id:to_s ()] = true end
		for file in pairs (used) do if file:sub (1, #project + 1) == project .. "\t" then n = n + 1 end end
		wav = string.format ("%s/%s-poptune-%d.wav", DIR, project, n)
		os.remove (wav)
		if not run (quote (CLI) .. " render " .. quote (DIR .. "/" .. project .. ".poptune") .. " -o " .. quote (wav), wav) then return end
		local files = C.StringVector ()
		files:push_back (wav)
		Editor:do_import (files, Editing.ImportDistinctFiles, Editing.ImportAsRegion, ARDOUR.SrcQuality.SrcBest,
			ARDOUR.MidiTrackNameSource.SMFFileAndTrackName, ARDOUR.MidiTempoMapDisposition.SMFTempoIgnore,
			Temporal.timepos_t (0), ARDOUR.PluginInfo (), ARDOUR.Track (), false)
		os.remove (wav)
		for id, r in ARDOUR.RegionFactory.regions ():iter () do
			if not before[id:to_s ()] and r:whole_file () and not r:to_audioregion ():isnil () then
				cover (r:source (0):to_filesource ():path ():match ("[^/]*$"), 0, r:length ():samples (), project)
				sounds[project] = r
				return r
			end
		end
		say ("Ardour did not import the corrected sound.")
	end

	local list, work, effects = selected (), {}, 0
	for _, r in ipairs (list) do
		local project, first = project_of (r)
		if project then work[#work + 1] = { r = r, project = project, first = first } end
	end
	if #work == 0 then
		say (#list == 0 and "Select the region to replace first." or "This region has not been opened in PopTune, or it was made longer since.")
		return
	end
	for _, w in ipairs (work) do
		w.sound = sound_of (w.project)
		if not w.sound then return end
	end

	Session:begin_reversible_command ("Bring back from PopTune")
	for _, w in ipairs (work) do
		local r, old = w.r, w.r:to_audioregion ()
		local list = track_of (r):playlist ()
		list:to_stateful ():clear_changes ()
		local new = ARDOUR.RegionFactory.clone_region (w.sound, true, false)
		-- shorter first: a start that would push the end out of the file is refused
		new:set_length (r:length ())
		new:set_start (Temporal.timepos_t (w.first))
		new:set_name (r:name ())
		local a = new:to_audioregion ()
		a:set_scale_amplitude (old:scale_amplitude ())
		a:set_fade_in_length (old:fade_in_length ():samples ())
		a:set_fade_out_length (old:fade_out_length ():samples ())
		a:set_fade_in_active (old:fade_in_active ())
		a:set_fade_out_active (old:fade_out_active ())
		local gain = a:envelope ():list ()
		gain:clear_list ()
		for e in old:envelope ():list ():events ():iter () do gain:add (e.when, e.value, false, true) end
		a:set_envelope_active (old:envelope_active ())
		new:set_muted (r:muted ())
		new:set_opaque (r:opaque ())
		if not r:nth_plugin (0):isnil () then effects = effects + 1 end
		local layer = r:layer ()
		list:remove_region (r)
		list:add_region (new, r:position (), 1, false, 0, 0, false)
		while new:layer () > layer do
			local was = new:layer ()
			list:lower_region (new)
			if new:layer () >= was then break end
		end
		Session:add_stateful_diff_command (list:to_statefuldestructible ())
	end
	if not Session:abort_empty_reversible_command () then Session:commit_reversible_command (nil) end
	if effects > 0 then say ("The region had effects of its own: put them again on the corrected region.") end
end end
