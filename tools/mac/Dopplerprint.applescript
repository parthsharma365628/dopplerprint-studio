-- The Mac app: asks about downloads, runs the server inside this bundle, and stops it on Quit. Built by build.sh.
global started, finished, serverUrl -- finished: quit at the next idle, as quitting inside run does nothing

on run
	set started to false
	set finished to false
	set serverUrl to ""
	stopServer() -- one left over from a copy that was forced to quit; its recordings and searches are kept
	activate
	try
		set answer to button returned of (display dialog "Finding where a recording was made needs flight logs. With a rough place, a new date downloads about 0.1 to 0.6 GB, more near big cities. Without one it is about 3.5 GB." & return & return & "Seeing and fixing curves needs no download. Searching many days takes far more; the page says how much first." & return & return & "Dopplerprint opens in your browser. Quit it from the Dock to stop." with title "Dopplerprint" buttons {"Quit", "No Downloads", "Allow Downloads"} default button "No Downloads" cancel button "Quit" with icon note)
	on error number -128
		set finished to true
		return
	end try
	startServer(answer is "Allow Downloads")
end run

on startServer(allowed)
	set program to quoted form of (POSIX path of (path to me) & "Contents/Resources/dopplerprint")
	do shell script "mkdir -p " & dataDir() & " && { nohup " & program & " serve --cache " & dataDir() & " --allow-download " & allowed & " >" & logFile() & " 2>&1 </dev/null & }"
	repeat 60 times
		delay 0.5
		-- The port is another one when 8737 is taken.
		set found to do shell script "sed -n 's/.* is running at \\(http[^ ]*\\).*/\\1/p' " & logFile() & " | head -1"
		if found is not "" then
			set serverUrl to found
			set started to true
			showPage()
			return
		end if
		if not isRunning() then exit repeat
	end repeat
	sayStopped()
end startServer

on reopen
	if serverUrl is not "" then showPage()
end reopen

on idle
	if started and not isRunning() then sayStopped()
	if finished then quit
	return 5
end idle

on quit
	stopServer()
	continue quit
end quit

on sayStopped()
	set started to false
	set why to do shell script "tail -n 5 " & logFile()
	activate
	display dialog "Dopplerprint stopped." & return & return & why with title "Dopplerprint" buttons {"OK"} default button 1 with icon caution
	set finished to true
end sayStopped

-- Only servers started from an app like this one, on this app's data folder, by this person.
on findServer()
	return "pgrep -U $(id -u) -f \"^/.*/Contents/Resources/dopplerprint serve --cache $HOME/Library/Application Support/Dopplerprint \""
end findServer

on isRunning()
	return (do shell script findServer() & " >/dev/null && echo yes || echo no") is "yes"
end isRunning

on stopServer()
	do shell script "for i in $(seq 50); do p=$(" & findServer() & ") || exit 0; kill $p; sleep 0.1; done; kill -9 $p || true"
end stopServer

on showPage()
	do shell script "open " & quoted form of serverUrl
end showPage

on dataDir()
	return "\"$HOME/Library/Application Support/Dopplerprint\""
end dataDir

on logFile()
	return "\"$HOME/Library/Application Support/Dopplerprint/server.log\""
end logFile
