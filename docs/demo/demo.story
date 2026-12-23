# The demo in the README, docs/demo.gif. `sh docs/demo/record.sh` plays it.
# drive.py has the commands. $PROJECT_NAME and $OTHER_NAME are clones of two
# repositories in the folder $STAGE_SHOWN: see stage.sh. The prompts and the
# searches are about koalaty and boredgames, so change them for other ones.
#
# One small change runs through it: an agent rewords a message, a second one
# finds the docs that quote it, and what that one found is pasted to the first.

# Not in the gif: a space in each project, an agent that has answered already, and no other space.
hide
wait / (NORMAL|INPUT) / 30
key ctrl+;
key space
type another folder
key enter
wait /New space/
key tab tab
type $STAGE_SHOWN/$OTHER_NAME
key ctrl+s
wait / INPUT /
sleep 1.5
type clear; claude "In three short lines: how does a voting round end? Read only."
key enter
wait /Trust this folder|mode on/ 25
sleep 1.5
if /Trust this folder/ key down
if /Trust this folder/ key enter
agent $OTHER_NAME done 60
sleep 1
key ctrl+;
key i
sleep 1
key ctrl+;
key space
type another folder
key enter
wait /New space/
key tab tab
type $STAGE_SHOWN/$PROJECT_NAME
key ctrl+s
wait / INPUT /
sleep 1.5
type clear; claude
key enter
wait /Trust this folder|mode on/ 25
sleep 1.5
if /Trust this folder/ key down
if /Trust this folder/ key enter
wait /mode on/ 25
key ctrl+c ctrl+c
sleep 2
type clear
key enter
key ctrl+;
key j
sleep 1
key d w
sleep 0.8
key y
sleep 1.5
key k
sleep 1.5
show
sleep 1.5

slide Spaces and scope | j k = next, previous space | g p = pick the projects the sidebar shows
sleep 1
key j
sleep 1
key k
sleep 1
key g p
sleep 1
type $PROJECT_NAME
sleep 0.6
key enter
sleep 2

slide A worktree with an agent in it | a w = new git worktree, as its own space | enter = send, and back to normal mode
sleep 0.5
key a w
wait /New worktree/
sleep 0.6
type demo/wording
sleep 0.6
key ctrl+s
wait / INPUT / 30
sleep 1.5
type claude
key enter
wait /mode on/ 30
sleep 1
fast 2.5
type In src/actions.rs change the message "no agent is waiting" to "no agent needs you". Only that line: no build, test or commit. Answer with the place as path:line.
fast 1
sleep 0.5
key enter
wait / NORMAL / 15
sleep 1.5
fast 4
settled demo-wording 90
fast 1
wait /actions.rs:\d+/ 10
sleep 2

slide Spin off a second agent, with a skill | /spin-off = the agent opens a tab and briefs a new agent
sleep 0.5
key i
fast 2
type /spin-off new tab here: find the pages in docs/src that quote the old message. Read only. Answer only with path:line, one per line.
fast 1
sleep 0.5
key enter
wait / NORMAL / 15
fast 3
wait /NORMAL +1 .* 2 / 80
fast 1
sleep 2.5
fast 6
sleep 3
settled demo-wording 100
fast 1
sleep 1.5

slide Go to the agents that wait | n p = next, previous agent that is done or asks
sleep 0.5
key n
sleep 2
key p
sleep 1.5
key n
wait /docs/src/agents.md:\d+/ 10
sleep 1.5

slide Copy from one agent, paste to another | / = search the pane, in visual mode | V k = select lines | y = copy | 1 = the first tab
sleep 0.5
key /
sleep 0.4
type docs/src
key enter
sleep 0.8
key V
sleep 0.5
key k
sleep 1
key y
sleep 1.2
key 1
sleep 0.8
key i
type Reword these two as well, and list the changed places the same way:
key space
paste
sleep 1.2
key enter
wait / NORMAL / 15
sleep 2
fast 4
settled demo-wording 90
fast 1
sleep 2

slide Open what the agent changed, in Neovim | f = the files and links on screen | enter = open it at that line | ctrl+' = show, hide the space's Neovim
sleep 0.5
key f
sleep 1.2
type agents.md
sleep 1
key enter
wait /agents\.md.*81:/ 15
sleep 3.5
key ctrl+'
sleep 1.5

slide Start an agent from the shell | g a = every project in the sidebar again | a l = a pane to the right | `koalaty worktree` = what the skill uses: a worktree, a space and an agent
sleep 0.5
key g a
sleep 1
key k
sleep 0.4
key k
sleep 1
key a l
wait / INPUT /
sleep 1.2
fast 2.5
type koalaty worktree demo/tie --name tie -- claude "Which file decides a tied voting round? Then ask me, with your question tool, whether ties should go to a revote or a random pick. Change nothing."
fast 1
sleep 0.5
key enter
wait /terminal_name/ 20
sleep 2
key ctrl+;
sleep 1.5
fast 5
agent demo-tie blocked 90
fast 1
sleep 1.5

slide Answer an agent that asks | n = go to it, in whatever space it is | i = type
sleep 0.5
key n
sleep 2.5
key i
sleep 0.6
key down
sleep 0.6
key enter
sleep 1
key ctrl+;
sleep 0.5
fast 5
settled demo-tie 60
fast 1
sleep 1.5

slide Tabs and panes | a t = new tab | r t = rename it | a j = a pane below | ctrl+k ctrl+j = the pane above, below | z = zoom | [ ] = previous, next tab | d d = close the pane
sleep 0.5
key a t
wait / INPUT /
sleep 2.5
type git log --oneline -5
key enter
sleep 1
key ctrl+;
sleep 0.4
key r t
sleep 0.6
type review
key enter
sleep 1
key a j
wait / INPUT /
sleep 2.5
type ls
key enter
sleep 1
key ctrl+;
sleep 0.5
key ctrl+k
sleep 0.8
key ctrl+j
sleep 0.8
key z
sleep 1.2
key z
sleep 0.8
key [
sleep 1
key ]
sleep 1
key d d
sleep 1.5

slide Move around | j k = next, previous space | J K = next, previous agent | h l = back, forward, like a browser
sleep 0.5
key j
sleep 0.8
key j
sleep 0.8
key k
sleep 1
key J
sleep 1.2
key J
sleep 1.2
key K
sleep 1.2
key h
sleep 1
key h
sleep 1
key l
sleep 1.2

slide Find an agent, or a space | s s = every space, each with a code of digits | s h = every agent: type to filter
sleep 0.5
key s s
sleep 1.8
key 1 3
sleep 1.5
key s h
sleep 2
type tie
sleep 1.2
key enter
sleep 2

slide Every key | ? = by group | space = every command by name
sleep 0.5
key ?
sleep 3.5
key esc
sleep 0.6
key space
sleep 2
key esc
sleep 1.5
end

# Not in the gif: quit.
hide
key Q
