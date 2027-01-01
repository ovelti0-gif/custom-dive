//! Les demandes anglaises de tous les jours se font sur place, sans modèle, et une vraie tâche va toujours au modèle.
use buadive_agent::controller;
use buadive_core::{app_command, daily, english, french, halt};

fn local(text: &str) -> bool {
    let apps = buadive_cursor::AppCatalog::new_indexed();
    halt::words::whole(text) != halt::words::Heard::Other || app_command::parse(text).is_some() || daily::understand(text).is_some() || english::command(text).is_some() || french::command(text).is_some()
        || controller::early_request(text.trim_end_matches(['.', '!', '?']), &apps)
}

const HERE: &[&str] = &[
    // Son et musique
    "Turn the volume up.", "Turn it down a bit.", "Could you turn the volume down, please?", "Make it louder", "A little louder please", "Volume to 30", "Set the volume to 40 percent",
    "Turn down Spotify", "Lower the volume on Discord", "Max volume", "Mute", "Mute the sound", "Turn the sound off", "Turn the sound back on", "Unmute", "Mute my PC",
    "Pause the music", "Can you pause the music?", "Pause the video", "Pause Spotify", "Stop the music", "Resume the music", "Play the music", "Unpause", "Skip this song", "Next song please",
    "Play the next song", "Go to the previous song", "Play the last song again", "What song is this?", "What's this song called?", "What's playing?", "What's making that noise?", "Which app is making noise?",
    // Navigateur
    "Go back", "Go back a page", "Go to the previous page", "Go forward", "Refresh the page", "Reload this", "Close this tab", "Close the tab", "Can you close this tab please?", "Open a new tab", "Next tab",
    "Go to the next tab", "Switch tabs", "Previous tab", "Reopen the last tab", "Reopen the tab I just closed", "Zoom in", "Zoom in a little", "Zoom out", "Reset the zoom", "Find on this page",
    "Scroll down", "Scroll down a bit", "Keep scrolling", "Scroll up", "Scroll to the top", "Go to the top of the page", "Go to the bottom", "Scroll all the way down", "Page down",
    // Édition
    "Copy that", "Copy the text", "Paste it here", "Select all", "Select everything", "Undo that", "Undo the last action", "Redo", "Save the file", "Save this document", "Press enter", "Hit escape",
    // Fenêtres
    "Minimize this window", "Minimize everything", "Show me the desktop", "Show the desktop", "Maximize the window", "Make this full screen", "Go full screen", "Exit full screen",
    "Put the windows back", "Put everything back where it was", "Put Opera and Discord side by side", "Put Chrome on the left and Spotify on the right", "Split the screen in two",
    // Ouvrir
    "Open the calculator", "Open Spotify", "Can you open Discord for me?", "Launch Steam", "Open YouTube", "Go to Gmail", "Open my downloads", "Open the downloads folder", "Open the settings", "Start Notepad", "Pull up Chrome",
    "Bring up the calculator",
    // Questions
    "What time is it?", "What's the time?", "Can you tell me the time?", "Do you have the time?", "What day is it?", "What's today's date?", "What's the date tomorrow?", "What's 15% of 240?", "How much is 12 times 8?", "What's 240 divided by 3?",
    "How much RAM am I using?", "How's my PC doing?", "Why is my PC so slow?", "What's slowing down my computer?", "What's using all my memory?", "Is my download done?", "How's the download going?",
    "Create a folder called Recipes on the desktop", "Make a new folder named Test in my documents",
    // Préparer, alertes, routines
    "Get my PC ready for gaming", "Free up some RAM", "Close everything I don't need", "Tell me when my download is done", "Let me know when the download finishes", "Stop telling me about downloads", "Turn on download alerts",
    "What are my routines?", "Show my routines", "Work mode is Opera and Discord", "Create a work mode with Opera and Spotify",
    // L'assistant
    "What are you doing?", "What did you say?", "Say that again", "Show me your last answer", "Stop listening", "Go to sleep", "That's all for now", "Bye", "Hide yourself", "Come back", "Move to the bottom right",
    "Stop", "Stop everything", "Wait a second", "You misheard me", "That's not what I said",
];

const MODEL: &[&str] = &[
    "Close the deal with a nice email", "Open the document about the budget", "Play a game of chess with me", "Copy the third paragraph into Word", "Turn the picture into a drawing", "Write to Paul that I'm late",
    "Scroll down until you find the price", "What time is the match tonight?", "What's the time difference with Tokyo?", "Find the cheapest flight on this page", "Pause the video when the goal is scored", "Go back to the email from Anna",
    "Tell me when the video is over and close it", "Put a picture of a cat on the left", "Save this picture as cat in my documents", "Undo what you did in the second file", "Search for headphones and open the first result", "Close all the tabs except this one",
    "Open my last invoice", "Mute the person who is talking", "Why is the sky blue?", "Create a folder and move my photos into it", "Zoom in on the red car", "Press the blue button",
];

#[test]
fn everyday_english_needs_no_model() {
    let missed: Vec<_> = HERE.iter().filter(|t| !local(t)).collect();
    assert!(missed.is_empty(), "{} sur {} : {missed:#?}", missed.len(), HERE.len());
}

#[test]
fn a_real_task_still_reaches_the_model() {
    let taken: Vec<_> = MODEL.iter().filter(|t| daily::understand(t).is_some() || english::command(t).is_some() || app_command::parse(t).is_some()).collect();
    assert!(taken.is_empty(), "{taken:#?}");
}
