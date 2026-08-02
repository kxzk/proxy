# Codex Controls

This inventory comes from Codex desktop build `26.727.51351` on macOS. It lists the registered desktop commands that can serve as controller actions.

## How to use this inventory

- `Default macOS shortcut` is the keyboard sequence that the Rust daemon can emit now.
- `Assign shortcut` means Codex exposes the action, but the installed build has no default shortcut. Assign one in **Settings > Keyboard shortcuts** before mapping it.
- `OS global` works when Codex is not focused. `App` requires Codex to be the active app. `Context` works only when its related view or prompt is active.
- Command IDs are internal implementation details. Use keyboard shortcuts as the stable integration boundary.

## Controller-only action

`bringCodexToFront` is an action in our Rust program, not a Codex command. It should activate bundle ID `com.openai.codex` through macOS. Use this action for L4. The registered `hotkeyWindow` action controls the popout window and does not mean “focus the main Codex window.”

Recommended first mappings: `bringCodexToFront` to focus Codex, `composer.startDictation` for dictation, `composer.submit` to submit, and `nextThread` or `previousThread` for navigation.

## Focus and global voice

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Popout Window hotkey | `hotkeyWindow` | *Assign shortcut* | OS global | Show or hide Popout Window from anywhere on desktop Requires a local Codex workspace. |
| Hold-to-dictate hotkey | `globalDictationHold` | *Assign shortcut* | OS global | Hold anywhere on desktop to dictate where your cursor is |
| Toggle dictation hotkey | `globalDictationToggle` | *Assign shortcut* | OS global | Press once anywhere on desktop to dictate, then press again to stop |
| Realtime Voice | `realtimeVoice` | *Assign shortcut* | OS global | No additional restriction is declared. |

## Voice and dictation

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Toggle voice chat | `composer.startVoiceMode` | `Ctrl+Shift+V` | App | Start or stop voice chat |
| Toggle Microphone Mute | `realtimeVoice.toggleMicrophoneMute` | *Assign shortcut* | App | Electron desktop only. |
| Toggle Output Mute | `realtimeVoice.toggleOutputMute` | *Assign shortcut* | App | Electron desktop only. |
| End Call | `realtimeVoice.endCall` | *Assign shortcut* | App | Electron desktop only. |
| Start dictation | `composer.startDictation` | `Ctrl+Shift+D` | App, Native menu | Start dictation in the current composer |

## Composer and approval

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Open model picker | `composer.openModelPicker` | `Ctrl+Shift+M` | App | Open the composer model picker |
| Open project picker | `composer.openProjectPicker` | `Command+Alt+Shift+O` | App | Open the composer project picker |
| Send message | `composer.submit` | *Assign shortcut* | App | Send the current composer message |
| Add photos | `composer.addPhotos` | *Assign shortcut* | App | Add photos to the active composer Electron desktop only. |
| Capture Appshot | `composer.captureAppshot` | *Not configurable* | Context | Electron desktop only. |
| Attach files and folders | `composer.addFiles` | *Assign shortcut* | App | Attach files and folders to the active composer Electron desktop only. |
| Toggle Fast mode | `composer.toggleFastMode` | *Assign shortcut* | App | Turn Fast mode on or off in the current composer |
| Increase reasoning effort | `composer.increaseReasoningEffort` | *Assign shortcut* | App | Increase the current composer reasoning effort |
| Decrease reasoning effort | `composer.decreaseReasoningEffort` | *Assign shortcut* | App | Decrease the current composer reasoning effort |
| Cycle reasoning effort | `composer.cycleReasoningEffort` | *Assign shortcut* | App | Cycle through composer reasoning effort options |
| Toggle plan mode | `composer.togglePlanMode` | *Assign shortcut* | App | Turn plan mode on or off in the current composer |
| Toggle Local/Worktree | `composer.toggleWorktreeMode` | *Assign shortcut* | App | Switch the current composer between local and a new worktree Electron desktop only. |
| Approve request | `approval.approve` | `Enter` | App | Approve the active request |
| Decline request | `approval.decline` | `Escape` | App | Decline the active request |

## Tasks and conversations

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Rename chat | `renameThread` | `Command+Alt+R` | Native menu | Rename the current chat |
| New chat | `newTask` | `Command+N`<br>`Command+Shift+O` | Command menu, Native menu | Start a new chat |
| New standalone chat | `newProjectlessTask` | `Command+Alt+O` | Command menu, Native menu | Start a new chat outside of any project Codex mode only. Requires a local Codex workspace. Electron desktop only. |
| Quick chat | `quickChat` | `Command+Alt+N` | App, Command menu | Start a lightweight chat in the quick composer ChatGPT mode only. |
| Open in new window | `openThreadInNewWindow` | *Assign shortcut* | Command menu, Native menu | Open the current chat in a new window Codex mode only. |
| Archive chat | `archiveThread` | `Command+Shift+A` | Command menu, Native menu | Archive the current chat |
| Toggle pin | `toggleThreadPin` | `Command+Alt+P` | Command menu, Native menu | Pin or unpin the current chat |
| Copy as Markdown | `copyConversationMarkdown` | *Assign shortcut* | Context | Copy the current chat as Markdown |
| Open side chat | `openSideChat` | `Command+Alt+S` | App, Command menu | Open the current chat in a side chat Codex mode only. Requires a local Codex workspace. Electron desktop only. |
| Continue in new chat | `forkThread` | *Assign shortcut* | App | Create a new chat from the current chat |

## Navigation

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Switch chat… | `searchChats` | *Assign shortcut* | Command menu, Native menu | Search and switch to a chat Electron desktop only. |
| Toggle activity view | `togglePriorityFilter` | `Command+Alt+U` | App, Command menu | Turn the sidebar activity view on or off |
| Previous tab | `previousTab` | `Ctrl+Shift+Tab`<br>`Command+Shift+[`<br>`Command+Alt+Left` | App | Switch to the previous tab Electron desktop only. |
| Previous chat | `previousThread` | `Command+Shift+[`<br>`Command+Alt+Left` | Command menu, Native menu | Switch to the previous chat |
| Previous recently viewed chat | `previousRecentThread` | `Ctrl+Shift+Tab` | App | Cycle to the previous recently viewed chat Electron desktop only. |
| Next tab | `nextTab` | `Ctrl+Tab`<br>`Command+Shift+]`<br>`Command+Alt+Right` | App | Switch to the next tab Electron desktop only. |
| Next chat | `nextThread` | `Command+Shift+]`<br>`Command+Alt+Right` | Command menu, Native menu | Switch to the next chat |
| Next recently viewed chat | `nextRecentThread` | `Ctrl+Tab` | App | Cycle to the next recently viewed chat Electron desktop only. |
| Switch to Chat | `switchToMode1` | `Ctrl+1` | App, Command menu | Switch to Chat Electron desktop only. |
| Switch to Work | `switchToMode2` | `Ctrl+2` | App, Command menu | Switch to Work Electron desktop only. |
| Switch to Codex | `switchToMode3` | `Ctrl+3` | App, Command menu | Switch to Codex Electron desktop only. |
| Back | `navigateBack` | `Command+[`<br>`MouseBack` | Command menu, Native menu | Go back in navigation history |
| Forward | `navigateForward` | `Command+]`<br>`MouseForward` | Command menu, Native menu | Go forward in navigation history |

## Workspace and Git

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Copy conversation path | `copyConversationPath` | `Command+Alt+Shift+C` | Native menu | Copy the current chat path Requires a local Codex workspace. |
| Copy deeplink | `copyDeeplink` | `Command+Alt+L` | Native menu | Copy a deeplink to the current chat |
| Copy session id | `copySessionId` | `Command+Alt+C` | Native menu | Copy the current chat session ID |
| Copy working directory | `copyWorkingDirectory` | `Command+Shift+C` | Native menu | Copy the current chat working directory Requires a local Codex workspace. |
| Search Files… | `searchFiles` | `Command+P` | Native menu | Search files Requires a local Codex workspace. |
| Commit or push | `git.commit` | *Assign shortcut* | App, Command menu | Open commit or push options Codex mode only. Requires a local Codex workspace. |
| Create PR | `git.createPullRequest` | *Assign shortcut* | App, Command menu | Open pull request creation options Codex mode only. Requires a local Codex workspace. |
| Create draft PR | `git.createDraftPullRequest` | *Assign shortcut* | App, Command menu | Open draft pull request creation options Codex mode only. |
| Create branch | `git.createBranch` | *Assign shortcut* | App, Command menu | Open branch creation options Codex mode only. |
| Merge PR | `git.mergePullRequest` | *Assign shortcut* | App, Command menu | Open pull request merge options Codex mode only. |
| Open PR on GitHub | `git.openPullRequest` | *Assign shortcut* | App, Command menu | Open the pull request linked to the current chat Codex mode only. Requires a local Codex workspace. |
| Open folder | `openFolder` | `Command+O` | Command menu, Native menu | Add a local project to Codex Codex mode only. |

## Panels, browser, and terminal

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Reload Browser Page | `reloadBrowserPage` | `Command+R` | Native menu | Reload the active browser page |
| Force Reload Browser Page | `hardReloadBrowserPage` | `Command+Shift+R` | Native menu | Force reload the active browser page |
| Toggle File Tree | `toggleFileTreePanel` | `Command+Shift+E` | Native menu | Toggle the file tree panel Requires a local Codex workspace. |
| Toggle sidebar | `toggleSidebar` | `Command+B` | Command menu, Native menu | Show or hide the sidebar |
| Toggle bottom panel | `toggleBottomPanel` | `Command+J` | Command menu, Native menu | Show or hide the bottom panel Codex mode only. Requires a local Codex workspace. |
| Toggle pinned summary | `togglePinnedSummary` | *Assign shortcut* | Command menu, Native menu | Show or hide the pinned summary |
| Open terminal | `toggleTerminal` | *Assign shortcut* | Command menu, Native menu | Open the terminal panel Codex mode only. Requires a local Codex workspace. |
| Open browser tab | `openBrowserTab` | `Command+T` | Command menu, Native menu | Open a new browser tab Codex mode only. |
| Toggle browser panel | `toggleBrowserPanel` | `Command+Shift+B` | Command menu, Native menu | Show or hide the browser panel Codex mode only. |
| Open review tab | `openReviewTab` | `Ctrl+Shift+G` | App, Command menu | Open the review tab Codex mode only. Requires a local Codex workspace. |
| Toggle review | `toggleReviewTab` | *Assign shortcut* | App | Show or hide Review for the current Git-backed chat Requires a local Codex workspace. |
| Toggle Review panel | `toggleSidePanel` | `Command+Alt+B` | Command menu, Native menu | Show or hide Review for the current chat Codex mode only. |
| Toggle maximize side panel | `toggleMaximizeSidePanel` | *Assign shortcut* | App | Expand or restore the side panel |
| Find | `findInThread` | `Command+F` | Command menu, Native menu | Search the current chat |
| Go to line | `goToLine` | `Command+L` | App, Command menu | Go to a line in the current file Electron desktop only. |
| Focus browser address bar | `focusBrowserAddressBar` | `Command+L` | Command menu, Native menu | Focus the in-app browser address bar Codex mode only. |
| Browser back | `navigateBrowserBack` | `Command+Left` | App | Go back in browser history Electron desktop only. |
| Browser forward | `navigateBrowserForward` | `Command+Right` | App | Go forward in browser history Electron desktop only. |

## Configuration and skills

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Settings | `settings` | `Command+,` | Command menu, Native menu | Open Codex settings |
| MCP | `mcpSettings` | *Assign shortcut* | Command menu | Configure MCP servers |
| Personality | `personalitySettings` | *Assign shortcut* | Command menu | Adjust tone and response style |
| Import from other AI apps | `importExternalAgent` | *Assign shortcut* | Command menu | Import from other AI apps Codex mode only. Requires a local Codex workspace. Electron desktop only. |
| Keyboard shortcuts | `keyboardShortcuts` | *Assign shortcut* | Command menu | Customize keyboard shortcuts |
| Show keyboard shortcuts | `showKeyboardShortcuts` | `Command+/` | App, Native menu | Show the shortcuts available right now Electron desktop only. |
| Force reload skills | `forceReloadSkills` | *Assign shortcut* | Command menu | Refresh the skill catalog for the current context Codex mode only. Requires a local Codex workspace. |
| Install Codex Workspace | `installPrimaryRuntime` | *Assign shortcut* | Command menu | Install dependencies for advanced local features Codex mode only. Requires a local Codex workspace. |
| Go to skills | `openSkills` | *Assign shortcut* | Command menu | Browse installed and recommended skills Codex mode only. Requires a local Codex workspace. |

## Application and diagnostics

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Close Tab | `closeTab` | `Command+W` | Native menu | Close the active tab |
| Close | `closeWindow` | `Command+W` | Native menu | Close the active window |
| New Window | `newWindow` | `Command+Shift+N` | Native menu | Open a new window |
| Open command menu | `openCommandMenu` | `Command+K`<br>`Command+Shift+P` | Native menu | Open the command menu |
| Start Trace Recording | `toggleTraceRecording` | `Command+Shift+S` | Native menu | Start or stop trace recording |
| Open control window | `openControlWindow` | *Assign shortcut* | Command menu | Open the voice chat control window |
| Undo last action | `undoAppAction` | `Command+Z` | App, Command menu | Undo the most recent app action Electron desktop only. |
| Redo last action | `redoAppAction` | `Command+Shift+Z` | App, Command menu | Redo the most recently undone app action Electron desktop only. |
| Show pet | `openAvatarOverlay` | *Assign shortcut* | Command menu, Native menu | Open the pet overlay Codex mode only. |
| Manage scheduled tasks | `manageTasks` | *Assign shortcut* | Command menu | Create or manage scheduled tasks from the current page Codex mode only. Requires a local Codex workspace. |
| Process Manager | `openProcessManager` | `Ctrl+Alt+M` | App, Command menu, Native menu | View and manage processes started by Codex chats Codex mode only. Requires a local Codex workspace. Electron desktop only. |
| Log out | `logOut` | *Assign shortcut* | Command menu, Native menu | Sign out of Codex |
| Feedback | `feedback` | *Assign shortcut* | Command menu | Send product feedback to the ChatGPT team |

## Dynamic slots

| Action | Command ID | Default macOS shortcut | Exposure | Notes |
|---|---|---|---|---|
| Environment action 1 | `environmentAction1` | `Command+Shift+D` | App | Run the environment action in this shortcut slot |
| Environment action 2 | `environmentAction2` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Environment action 3 | `environmentAction3` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Environment action 4 | `environmentAction4` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Environment action 5 | `environmentAction5` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Environment action 6 | `environmentAction6` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Environment action 7 | `environmentAction7` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Environment action 8 | `environmentAction8` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Environment action 9 | `environmentAction9` | *Assign shortcut* | App | Run the environment action in this shortcut slot |
| Go to chat 1 | `thread1` | `Command+1` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 2 | `thread2` | `Command+2` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 3 | `thread3` | `Command+3` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 4 | `thread4` | `Command+4` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 5 | `thread5` | `Command+5` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 6 | `thread6` | `Command+6` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 7 | `thread7` | `Command+7` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 8 | `thread8` | `Command+8` | Native menu | Open the visible chat in this shortcut slot |
| Go to chat 9 | `thread9` | `Command+9` | Native menu | Open the visible chat in this shortcut slot |

## Integration limits

Codex does not expose a documented external API for these UI commands. The first daemon version should bring Codex forward and emit configurable keyboard shortcuts. It should not depend on internal command IDs or bundled application code.

Some commands are state-dependent. Approval actions need an open approval prompt. Browser actions need a browser tab. Voice-call actions need an active voice session. Dynamic environment and conversation slots depend on the current sidebar order.

Pinned-task and project navigation need state that Codex does not expose through a documented external API. PROXY reads that private local state through one typed adapter. The adapter discovers the newest `state_<n>.sqlite` database and validates the required `threads` columns. PROXY returns a compatibility error when the local schema does not match the expected contract.
