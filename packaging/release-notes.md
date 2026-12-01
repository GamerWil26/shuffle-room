## Windows playback and YouTube input fixes

Download **shuffle-room-0.1.1-windows-x64.zip**, choose **Extract All**, then double-click **Start Shuffle Room.cmd**. The launcher fetches pinned, checksum-verified mpv, FFmpeg, ffprobe, yt-dlp and Deno for the current user. Initial setup needs internet access. The executable is unsigned.

* A dropped video now plays first and its siblings join the shuffle. A folder, an Internet Shortcut and a video each get the appropriate action.
* Copy a YouTube address and click **Paste link**, use **Ctrl+V** and **Enter** in the link field, or drag a browser URL into the controller. The app saves the link as a small shortcut in the chosen folder.
* Missing tools, failed output devices, empty folders and individual unreadable clips now have distinct messages. Output-device errors keep the clip available for retry.

See TESTING.md for synthetic playback measurements and the exact platform checks.
