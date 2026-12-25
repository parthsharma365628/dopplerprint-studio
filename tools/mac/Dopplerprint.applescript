-- The Mac app: asks about downloads, runs the server inside this bundle, and stops it on Quit. Built by build.sh.
global serverPid, serverUrl

on run
	set serverPid to ""
	set serverUrl to "http://127.0.0.1:8737/"
	try
		do shell script "curl -sf -m 3 -o /dev/null " & serverUrl & "api/info"
		set isUp to true
	on error
		set isUp to false
	end try
	if isUp then
		-- Left over from a copy that was forced to quit: take it over, so that Quit stops it. One started elsewhere is only shown.
		set serverPid to do shell script "p=$(cat " & pidFile() & " 2>/dev/null) && ps -p \"$p\" -o comm= | grep -q '/dopplerprint$' && echo \"$p\" || true"
		showPage()
		if serverPid is "" then quit
		return
	end if
	activate
	try
		set answer to button returned of (display dialog "Finding where a recording was made needs flight logs. With a rough place, a new date downloads about 0.1 to 0.6 GB, more near big cities. Without one it is about 3.5 GB." & return & return & "Seeing and fixing curves needs no download." & return & return & "Dopplerprint opens in your browser. Quit it from the Dock to stop." with title "Dopplerprint" buttons {"Quit", "No Downloads", "Allow Downloads"} default button "No Downloads" cancel button "Quit" with icon note)
	on error number -128
		quit
		return
	end try
	startServer(answer is "Allow Downloads")
end run

on startServer(allowed)
	set program to quoted form of (POSIX path of (path to me) & "Contents/Resources/dopplerprint")
	set serverPid to do shell script "mkdir -p " & dataDir() & " && { nohup " & program & " serve --cache " & dataDir() & " --allow-download " & allowed & " >" & logFile() & " 2>&1 </dev/null & echo $! | tee " & pidFile() & "; }"
	repeat 60 times
		-- The port is another one when 8737 is taken.
		set found to do shell script "sed -n 's/.* is running at \\(http[^ ]*\\).*/\\1/p' " & logFile() & " | head -1"
		if found is not "" then
			set serverUrl to found
			showPage()
			return
		end if
		if not isRunning() then exit repeat
		delay 0.5
	end repeat
	sayStopped()
end startServer

on reopen
	if serverPid is not "" then showPage()
end reopen

on idle
	if serverPid is not "" and not isRunning() then sayStopped()
	return 5
end idle

on quit
	if serverPid is not "" and isRunning() then do shell script "kill " & serverPid & "; rm -f " & pidFile()
	set serverPid to ""
	continue quit
end quit

on sayStopped()
	set why to do shell script "tail -n 5 " & logFile()
	activate
	display dialog "Dopplerprint stopped." & return & return & why with title "Dopplerprint" buttons {"OK"} default button 1 with icon caution
	quit
end sayStopped

on isRunning()
	return (do shell script "ps -p " & serverPid & " -o comm= | grep -q '/dopplerprint$' && echo yes || echo no") is "yes"
end isRunning

on showPage()
	do shell script "open " & quoted form of serverUrl
end showPage

on dataDir()
	return "\"$HOME/Library/Application Support/Dopplerprint\""
end dataDir

on pidFile()
	return "\"$HOME/Library/Application Support/Dopplerprint/server.pid\""
end pidFile

on logFile()
	return "\"$HOME/Library/Application Support/Dopplerprint/server.log\""
end logFile
