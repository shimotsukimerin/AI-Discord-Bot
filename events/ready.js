const Discord = require('discord.js');
const chalk = require('chalk');

module.exports = async (client) => {

    await client.user.setPresence({
        activities: [
            {
                name: `you.`,
                type: Discord.ActivityType.Watching
            }
        ],
        status: 'online'
    });

    console.log(`Logged in as ${clientUser.user.tag}`);

};