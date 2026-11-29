import { storyFor } from './reports.ts';

// CI passes the event and branch; locally the branch is read from Git. `main` needs an explicit STORY.
const branch = process.argv[2] ?? (process.env.GITHUB_REF_NAME || 'main');
const story = storyFor({ source: 'branch', branch, event: process.argv[3] ?? 'push' }) ?? (process.env.STORY ? storyFor({ source: 'input', value: process.env.STORY }) : null);
if (!story) {
  console.error(`Cannot derive a story from branch ${branch}: name it story/<ref> or set STORY.`);
  process.exitCode = 1;
} else {
  process.stdout.write(story);
}
