card.name = "Test Target"
card.type = "spell"
card.text = "Give a minion +1 attack."
card.cost = 1
card.target_on_play = "minions"

function card.onplay(self, owner)
    if not self.target then
       	return
    end

    local card = self.target:as_card()
    if not card then
    	return
    end

    card.attack = card.attack + 1
end
