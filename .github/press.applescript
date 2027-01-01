-- SPDX-License-Identifier: Apache-2.0
-- Touches what has one of these names in the simulator, as a screen reader knows it.
-- Without a name it lists all names.
on run wanted
	set found to ""
	tell application "Simulator" to activate
	tell application "System Events" to tell process "Simulator"
		set frontmost to true
		repeat with one in (entire contents of window 1)
			try
				set {sort, caption, {x, y}, {w, h}} to {role of one, description of one, position of one, size of one}
				set shown to ""
				try
					set shown to title of one
				end try
				if shown is "" or shown is missing value then
					try
						set shown to value of one as text
					end try
				end if
				repeat with aim in wanted
					if caption is (aim as text) or shown is (aim as text) then
						click at {x + w / 2, y + h / 2}
						return "TOUCHED " & aim & " at " & x & "," & y & " size " & w & "," & h
					end if
				end repeat
				set found to found & sort & " | " & caption & " | " & shown & " | " & x & "," & y & " " & w & "x" & h & linefeed
			end try
		end repeat
	end tell
	return "NOT FOUND " & wanted & linefeed & found
end run
