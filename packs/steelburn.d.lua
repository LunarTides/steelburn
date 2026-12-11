---@meta

---@class Card
---@field name string
---@field cost number
---@field text string
---@field type "minion"|"spell"
---@field id string
---@field attack number
---@field health number
---@field owner Player
---@field dead boolean
---@field is_in_hand boolean
---@field is_on_board boolean
---@field is_in_deck boolean
---@field target_on_play "none"|"all"|"players"|"minions"|"enemy_minions"|"friendly_minions" Make player choose a target before playing the card.
---@field target Target|nil The target that has been selected when using `target_on_play`.
Card = {}

---Called when the card is played from the player's hand.
---@param self Card
---@param owner Player
function Card.onplay(self, owner) end

---Called whenever an event is broadcast.
---@param self Card
---@param owner Player
---@param event Event
function Card.event(self, owner, event) end

card = Card

---@class Player
---@field is_starting_player boolean
---@field username string
---@field mana number
---@field opponent Player
Player = {}

---Send a packet to the player's client.
---@param type string
---@param data table
function Player:send_packet(type, data) end

---Send a `message` packet to the player's client.
---This message will be shown to the player.
---@param text string The message
---@param type? "info"|"error" The type of message to send
function Player:send_message(text, type) end

---@class Target
Target = {}

---Return if this target is a card.
---@return boolean
function Target:is_card() end

---Return if this target is a player.
---@return boolean
function Target:is_player() end

---Return this target as a card. Returns nil if the target is a player.
---@return Card|nil
function Target:as_card() end

---Return this target as a player. Returns nil if the target is a card.
---@return Player|nil
function Target:as_player() end

---Return the "closest" player to this target. If this target is a player, it returns the player. If this target is a card, it returns the card's owner.
---@return Player
function Target:closest_player() end

----- Events -----

---@class Event
---@field cancelled boolean
Event = {}

---Cancel this event. This will prevent, e.g. attacks from going through.
function Event:cancel() end

---Return this event as an attack event.
---@return AttackEvent|nil
function Event:as_attack() end

---@class AttackEvent
---@field attacker Target
---@field target Target
AttackEvent = {}

---Return a copy of how the attacker and target would look like after the attack.
---@return Target attacker, Target target, string|nil error
function AttackEvent:simulate() end
